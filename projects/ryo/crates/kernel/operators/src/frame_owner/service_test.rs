//! Observe the supplied frame across file and request boundaries.
use super::interface::FrameOwnerServicePort;
use super::service::FrameOwnerService;
use super::types::FrameLoan;
use crate::prepare::types::StepScope;
use crate::run::concepts::publication_session::interface::PublicationSessionServicePort as _;
use crate::run::concepts::{node_publication, worker_recipe};
use crate::run::service_test::{self as worker_tests, Calls, Protected};
use crate::run::types::FileBuffers;
use crate::run::types::{ColoringFingerprint, FrameColoring, FrameSlot, Publication, SlotColoring};
use crate::run::types::{NodeRows, NodeTable};
use crate::steps::types::PlanNodeId;
use crate::test_dispatch;
use crate::test_tables::{Store, TestTable};
use crate::worker_frame::interface::WorkerFrameServicePort as _;
use crate::worker_write::interface::WorkerWriteServicePort as _;
use crate::worker_write::types::WordBindingSlot;
use instrumentation::Off;
use instrumentation::recording::Recorder;
use ryo_table::fill_writer::interface::FillWriterServicePort;
use ryo_table::stored_read::interface::StoredReadServicePort as _;
use ryo_table::table::interface::TableServicePort as _;
use ryo_table::table::schema::Shape;
use ryo_table::table::types::{CellKind, CellWord, ShapeColumn, WordRenumbering};
use ryo_table::table_fill::interface::TableFillServicePort as _;
use ryo_table::worker_tables::interface::WorkerTablesServicePort;
use std::sync::Arc;

/// The complete table expected at one node, including shape and row order.
#[derive(Debug)]
struct ExpectedNode(PlanNodeId, NodeTable<TestTable>);

impl PartialEq<ExpectedNode> for FrameLoan<&FileBuffers<Store>> {
    fn eq(&self, other: &ExpectedNode) -> bool {
        NodeTable::from((self.0, other.0)) == other.1
    }
}

impl PartialEq<ExpectedNode> for FrameLoan<&mut FileBuffers<Store>> {
    fn eq(&self, other: &ExpectedNode) -> bool {
        NodeTable::from((&*self.0, other.0)) == other.1
    }
}

/// Compare a borrowed reader to the same independent rows as a retained table.
/// An empty result and an absent node have different meanings to the planner.
impl PartialEq<NodeTable<TestTable>> for NodeRows<<Store as WorkerTablesServicePort>::Reader<'_>> {
    fn eq(&self, other: &NodeTable<TestTable>) -> bool {
        match (self, other) {
            (Self::Absent, NodeTable::Absent) | (Self::Empty, NodeTable::Empty) => true,
            (Self::Materialized(actual), NodeTable::Materialized(expected)) => {
                let columns = expected.shape().as_ref();
                let rows = expected.rows_as_words();
                let column = |index| u32::try_from(index).expect("test column fits").into();
                usize::from(actual.width()) == columns.len()
                    && usize::from(actual.rows()) == rows.len()
                    && columns
                        .iter()
                        .enumerate()
                        .all(|(index, field)| actual.kind(column(index)) == field.kind)
                    && rows.iter().enumerate().all(|(index, cells)| {
                        let row = u32::try_from(index).expect("test row fits").into();
                        cells
                            .iter()
                            .enumerate()
                            .all(|(i, word)| u64::from(actual.cell(row, column(i))) == *word)
                    })
            }
            _ => false,
        }
    }
}

impl PartialEq<Protected> for FrameLoan<&FileBuffers<Store>> {
    fn eq(&self, other: &Protected) -> bool {
        self.0 == *other
    }
}

fn check(service: &mut impl FrameOwnerServicePort<Store = Store, Kit = Recorder>) {
    let node = 0.into();
    let local = PlanNodeId::from(1);
    let shape = test_dispatch::numeric_shape(1);
    let absent = ExpectedNode(node, NodeTable::Absent);
    let seeded = ExpectedNode(
        node,
        NodeTable::Materialized(TestTable::from_rows(&shape, &[&[37]])),
    );
    check_absent(service, node, local);
    let value = TestTable::from_rows(&shape, &[&[37]]);
    assert_ne!(service.view(), seeded);
    service.seed(node, value);
    assert_eq!(service.view(), seeded);
    assert_eq!(service.lend(), seeded);
    assert_eq!(service.rows(node), seeded.1);
    assert_eq!(service.table(node), seeded.1);
    // An empty file result is still live until the owner explicitly drops it.
    let publish = node_publication::factory::new(
        Off,
        worker_recipe::factory::new(Off, crate::run::concepts::writers::factory::new(Off)),
    );
    let forgotten = NodeTable::Absent;
    let install = |destination, loan: FrameLoan<&mut FileBuffers<Store>>| {
        worker_tests::publisher(&publish, loan.0).install(
            destination,
            Publication(NodeTable::Empty),
            StepScope::PerFile,
        );
    };
    install(local, service.lend());
    assert_eq!(service.table(local), NodeTable::Empty);
    assert_ne!(service.table(local), forgotten);
    service.ended();
    assert_eq!(service.table(local), forgotten);
    assert_eq!(service.view(), seeded);

    install(local, service.lend());
    assert_ne!(service.table(local), forgotten);
    service.clear_file_memo();
    assert_eq!(service.table(local), forgotten);
    assert_eq!(service.view(), seeded);

    install(local, service.lend());
    let released = [local];
    assert_ne!(service.table(local), forgotten);
    service.release_frame_nodes(&released);
    assert_eq!(service.table(local), forgotten);

    install(local, service.lend());
    let coloring = FrameColoring::Colored(Arc::new(SlotColoring {
        fingerprint: ColoringFingerprint(23),
        node_to_slot: Box::from([FrameSlot(0), FrameSlot(0), FrameSlot(0)]),
        slot_count: 1_usize.into(),
    }));
    assert_ne!(service.table(local), forgotten);
    service.set_coloring(coloring);
    assert_eq!(service.table(local), forgotten);

    // Protecting a colored node must move its result into the dedicated slot.
    install(local, service.lend());
    let protected = Protected(local);
    assert_ne!(service.view(), protected);
    service.protect(&released);
    assert_eq!(service.view(), protected);
    let neighbor = PlanNodeId::from(2);
    install(neighbor, service.lend());
    check_shared_slot(service, local, neighbor, node);
    assert_eq!(service.view(), seeded);
    // Publishing and releasing cached values never execute a kernel.
    assert_eq!(service.counts().step_runs, 0_u64.into());
    assert_eq!(
        service.operation_observer(),
        &Calls("operators.worker.frame", 1)
    );

    check_dictionary(service);
    assert_ne!(service.view(), absent);
    service.request_ended();
    assert_eq!(service.view(), absent);
    check_absent(service, node, local);
}

fn check_shared_slot(
    service: &mut impl FrameOwnerServicePort<Store = Store, Kit = Recorder>,
    protected: PlanNodeId,
    neighbor: PlanNodeId,
    seed: PlanNodeId,
) {
    assert_eq!(service.table(protected), NodeTable::Empty);
    assert_eq!(service.table(neighbor), NodeTable::Empty);
    // A restricted loan hides local rows while still exposing the request seed.
    {
        let restricted = service.restricted_frame();
        assert_eq!(restricted.table(protected), NodeTable::Absent);
        assert_eq!(restricted.table(neighbor), NodeTable::Absent);
        let NodeTable::Materialized(value) = restricted.table(seed) else {
            panic!("restricted worker lost the request seed");
        };
        assert_eq!(value.rows_as_words(), [[37]]);
    }
    assert_eq!(service.table(neighbor), NodeTable::Empty);
    service.release_frame_nodes(&[protected, neighbor]);
    assert_eq!(service.table(protected), NodeTable::Empty);
    assert_eq!(service.table(neighbor), NodeTable::Absent);
}

fn check_absent(
    service: &mut impl FrameOwnerServicePort<Store = Store, Kit = Recorder>,
    node: PlanNodeId,
    local: PlanNodeId,
) {
    assert_ne!(service.view(), Protected(local));
    let absent = ExpectedNode(node, NodeTable::Absent);
    assert_eq!(service.view(), absent);
    assert_eq!(service.lend(), absent);
    assert_eq!(service.rows(node), NodeTable::Absent);
    assert_eq!(service.table(node), NodeTable::Absent);
}

fn check_dictionary(service: &mut impl FrameOwnerServicePort<Store = Store, Kit = Recorder>) {
    let symbols = Shape::from(vec![ShapeColumn {
        name: String::from("name").into(),
        kind: CellKind::Symbol,
    }]);
    let prepared = service.writes().prepare(&symbols);
    assert_eq!(prepared, symbols);
    let mut fill = service.writes().write_filled(&prepared);
    fill.column(vec![1.into(), 0.into(), 1.into()].into());
    let slot = FillWriterServicePort::filled(fill).expect("one symbol column");
    assert!(matches!(
        service.word_slot(&slot),
        WordBindingSlot::Vacant(_)
    ));
    assert_eq!(
        service.operation_observer(),
        &Calls("operators.worker.bind_words", 0)
    );
    let WordBindingSlot::Vacant(bind) = service.word_slot(&slot) else {
        panic!("dropping the first loan must leave the word slot vacant")
    };
    let tables = crate::kernel_fixture::tables(Off);
    bind(tables.word_map(
        WordRenumbering(&[29.into(), 53.into()]),
        tables.reserved_words(CellWord::from(99)),
    ));
    assert!(matches!(service.word_slot(&slot), WordBindingSlot::Bound));
    assert_eq!(
        service.view().0.store.bound(&slot).rows_as_words(),
        [[53], [29], [53]]
    );
    assert_eq!(
        service.operation_observer(),
        &Calls("operators.worker.bind_words", 1)
    );
}

#[test]
fn frame_loans_observe_the_same_seed_until_request_end() {
    let kit = Recorder::default();
    check(&mut super::factory::new(
        Store::default(),
        kit.clone(),
        crate::write_policy::factory::new,
    ));
    let snapshot = kit.snapshot().expect("frame publication completed");
    let points = &snapshot.threads[&std::thread::current().id()].points;
    assert_eq!(points["operators.worker.frame"].calls, 1);
    assert_eq!(points["operators.worker.frame"].counts["rows_in"], 1);
    assert_eq!(points["operators.worker.bind_words"].calls, 1);
    assert_eq!(points["operators.worker.bind_words"].counts["rows_in"], 3);
}

#[test]
fn each_worker_keeps_its_own_seed_and_records_only_its_own_writes() {
    let first = Recorder::default();
    let second = Recorder::default();
    let shape = test_dispatch::numeric_shape(1);
    let node = 1.into();
    let mut left = super::factory::new(
        Store::<false>::default(),
        first.clone(),
        crate::write_policy::factory::new,
    );
    let mut right = super::factory::new(
        Store::default(),
        second.clone(),
        crate::write_policy::factory::new,
    );
    left.seed(node, TestTable::from_rows(&shape, &[&[17]]));
    left.ended();
    assert_eq!(first, Calls("operators.worker.frame", 1));
    assert_eq!(second, Calls("operators.worker.frame", 0));
    assert_eq!(right.table(node), NodeTable::Absent);
    check(&mut right);
    assert_eq!(
        left.table(node),
        NodeTable::Materialized(TestTable::from_rows(&shape, &[&[17]]))
    );
    left.request_ended();
    assert_eq!(left.table(node), NodeTable::Absent);
    assert_eq!(first, Calls("operators.worker.frame", 1));
    assert_eq!(first, Calls("operators.worker.bind_words", 0));
    assert_eq!(second, Calls("operators.worker.frame", 1));
    assert_eq!(second, Calls("operators.worker.bind_words", 1));
}

#[test]
fn publication_invalidates_answers_and_outlives_only_the_file() {
    let mut frame = super::factory::new(
        Store::<false>::default(),
        Off,
        crate::write_policy::factory::new,
    );
    let epoch = frame.view().0.scratch.known_epoch;
    let node = 0.into();
    let shape = test_dispatch::numeric_shape(1);
    frame.seed(node, TestTable::from_rows(&shape, &[&[34]]));
    assert_ne!(frame.view().0.scratch.known_epoch, epoch);
    frame.ended();
    let NodeTable::Materialized(table) = frame.table(node) else {
        panic!("the request seed was dropped with the file");
    };
    assert_eq!(table.rows_as_words(), [[34]]);
    frame.request_ended();
    assert!(matches!(frame.table(node), NodeTable::Absent));
}

// Fixtures that exercise individual operations borrow the same initialized state as a live worker.
impl<S: WorkerTablesServicePort> From<S> for FileBuffers<S> {
    fn from(store: S) -> Self {
        FrameOwnerService::new(store, Off, crate::write_policy::factory::new).into()
    }
}
