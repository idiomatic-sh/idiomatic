//! The worker and its borrowed frame must expose identical table lifetimes.
use super::super::test_worker;
use crate::file_run::interface::FileSessionServicePort as _;
use crate::frame_owner::interface::FrameOwnerServicePort;
use crate::frame_owner::types::FrameLoan;
use crate::observation::interface::ObservationServicePort;
use crate::prepare::types::StepScope;
use crate::run::concepts::node_publication::factory;
use crate::run::concepts::publication_session::interface::PublicationSessionServicePort as _;
use crate::run::interface::RunServicePort;
use crate::run::service_test as worker_tests;
use crate::run::types::{
    ColoringFingerprint, FileBuffers, FrameColoring, FrameSlot, NodeRows, NodeTable, Publication,
    RunCounts, SlotColoring,
};
use crate::steps::types::PlanNodeId;
use crate::test_tables::{Store, TestTable};
use crate::worker_frame::interface::WorkerFrameServicePort;
use crate::worker_write::interface::WorkerWriteServicePort;
use crate::worker_write::types::WordBindingSlot;
use instrumentation::Off;
use ryo_table::fill_writer::interface::FillWriterServicePort;
use ryo_table::stored_read::interface::StoredReadServicePort as _;
use ryo_table::table::interface::TableServicePort as _;
use ryo_table::table::types::{CellKind, CellWord, WordMap, WordRenumbering};
use ryo_table::table_fill::interface::TableFillServicePort;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;
use std::mem::ManuallyDrop;

use std::sync::Arc;

#[test]
fn projected_rows_and_word_bindings_obey_the_same_frame_contract() {
    let inputs: &[&[u64]] = &[&[19], &[15], &[19]];
    let mut outer = super::super::projections(inputs);
    let mut inner = super::super::projections(inputs);
    assert!(matches!(
        test_worker::execute(&mut outer),
        Ok(NodeTable::Materialized(_))
    ));
    assert!(matches!(
        test_worker::execute(&mut inner),
        Ok(NodeTable::Materialized(_))
    ));
    let run_rows = check_retention(&mut outer.worker);
    check_isolation(&outer.worker.restricted_frame());
    check(&mut outer.worker, RunServicePort::frame_mut, &run_rows);

    let owner = inner.worker.frame_owner();
    let owner_rows = check_retention(owner);
    check_isolation(&owner.restricted_frame());
    check(owner, |frame| frame.lend().0, &owner_rows);
}

fn check_isolation(loan: &impl WorkerFrameServicePort<Store>) {
    assert_eq!(loan.table(1.into()), NodeTable::Absent);
    assert_eq!(loan.counts().step_runs, 2_u64.into());
}

fn check_second_map(
    service: &mut impl WorkerFrameServicePort<Store>,
    other: &<Store as Tables>::Validated,
) {
    let tables = crate::kernel_fixture::tables(Off);
    // Equal raw columns may belong to distinct dictionaries. Binding one must
    // neither seal the other slot nor change the first map on a later write.
    let mut writes = service.writes();
    assert_eq!(writes.raw(other).rows(), 2.into());
    assert!(matches!(
        writes.reborrow().word_slot(other),
        WordBindingSlot::Vacant(_)
    ));
    let WordBindingSlot::Vacant(bind_other) = writes.reborrow().word_slot(other) else {
        panic!("the second dictionary must still accept its own map");
    };
    bind_other(tables.word_map(
        WordRenumbering(&[13.into(), 29.into()]),
        tables.reserved_words(CellWord::from(99)),
    ));
    assert!(matches!(
        writes.reborrow().word_slot(other),
        WordBindingSlot::Bound
    ));
    assert_eq!(writes.bound(other).rows_as_words(), [[29], [13]]);
}

fn check<W>(
    service: &mut W,
    frame: impl Fn(&mut W) -> &mut FileBuffers<Store>,
    retained: &TestTable,
) where
    W: WorkerFrameServicePort<Store>,
{
    let source = 0.into();
    let projected = 1.into();
    check_recoloring(service, projected, retained);
    let shape = super::super::worker_shape(&[("name", CellKind::Symbol)]);
    let prepared = service.writes().prepare(&shape);
    let fill_slot = |worker: &mut W| {
        let mut fill = worker.writes().write_filled(&prepared);
        TableFillServicePort::column(&mut fill, vec![1.into(), 0.into()].into());
        FillWriterServicePort::filled(fill).unwrap()
    };
    let slot = fill_slot(service);
    let other = fill_slot(service);
    let tables = crate::kernel_fixture::tables(Off);
    let WordBindingSlot::Vacant(bind) = service.word_slot(&slot) else {
        panic!("new slot must be unbound");
    };
    bind(tables.word_map(
        WordRenumbering(&[23.into(), 41.into()]),
        tables.reserved_words(CellWord::from(99)),
    ));
    check_second_map(service, &other);
    assert!(matches!(service.word_slot(&other), WordBindingSlot::Bound));
    assert_eq!(
        frame(service).store.bound(&other).rows_as_words(),
        [[29], [13]]
    );
    assert!(
        matches!(service.word_slot(&slot), WordBindingSlot::Bound),
        "the existing word map must be reused"
    );
    // Request seeds live outside the two per-file node ordinals.
    let request = 2.into();
    let buffers = frame(service);
    let bound = buffers.store.bound(&slot);
    service.seed(request, bound);
    worker_tests::publisher(
        &factory::new(
            Off,
            crate::run::concepts::worker_recipe::factory::new(
                Off,
                crate::run::concepts::writers::factory::new(Off),
            ),
        ),
        frame(service),
    )
    .install(source, Publication(NodeTable::Empty), StepScope::PerFile);
    assert!(matches!(service.rows(source), NodeRows::Empty));
    assert!(matches!(service.rows(projected), NodeRows::Absent));
    service.clear_file_memo();
    assert!(matches!(service.rows(source), NodeRows::Absent));
    assert_eq!(service.counts().step_runs, 2_u64.into());
    assert!(matches!(service.rows(request), NodeRows::Materialized(_)));
    service.ended();
    assert_eq!(service.counts().step_runs, 0_u64.into());
    assert_eq!(service.counts().nodes_made, 0_u64.into());
    let NodeTable::Materialized(mapped) = service.table(request) else {
        panic!("file cleanup discarded a request seed")
    };
    assert_eq!(mapped.rows_as_words(), [[41], [23]]);
    service.request_ended();
    assert!(matches!(service.rows(request), NodeRows::Absent));
    assert_eq!(mapped.rows_as_words(), [[41], [23]]);
}

fn check_recoloring(
    service: &mut impl WorkerFrameServicePort<Store>,
    projected: PlanNodeId,
    retained: &TestTable,
) {
    assert!(matches!(
        service.table(projected),
        NodeTable::Materialized(_)
    ));
    service.set_coloring(FrameColoring::Colored(Arc::new(SlotColoring {
        fingerprint: ColoringFingerprint(9),
        node_to_slot: Box::from([FrameSlot(0), FrameSlot(0)]),
        slot_count: 1_usize.into(),
    })));
    assert!(matches!(service.table(projected), NodeTable::Absent));
    assert_eq!(retained.rows_as_words(), [[19], [15]]);
}

fn check_retention(service: &mut impl WorkerFrameServicePort<Store>) -> TestTable {
    let source = 0.into();
    let projected = 1.into();
    assert_eq!(service.counts().step_runs, 2_u64.into());
    assert_eq!(service.counts().nodes_made, 2_u64.into());
    let NodeRows::Materialized(rows) = service.rows(source) else {
        panic!("the first projection must be live")
    };
    assert_eq!(rows.rows(), 2.into());
    assert_eq!(rows.cell(0.into(), 0.into()), 19.into());
    assert_eq!(rows.cell(1.into(), 0.into()), 15.into());
    let NodeTable::Materialized(retained) = service.table(projected) else {
        panic!("the second projection must be live")
    };

    service.protect(&[projected]);
    service.release_frame_nodes(&[source, projected]);
    assert!(matches!(service.rows(source), NodeRows::Absent));
    assert!(matches!(service.rows(projected), NodeRows::Materialized(_)));
    retained
}

#[test]
fn nested_projections_use_the_injected_owners_seed_policy() {
    check_seed_policy(
        crate::frame_owner::factory::new(Store::default(), Off, crate::write_policy::factory::new),
        29,
    );
    check_seed_policy(
        FirstSeed(crate::frame_owner::factory::new(
            Store::default(),
            Off,
            crate::write_policy::factory::new,
        )),
        13,
    );
}

fn check_seed_policy(frame: impl FrameOwnerServicePort<Store = Store>, expected: u64) {
    let tree = test_worker::empty_tree();
    let driver = worker_tests::prefix_driver(test_worker::prefix(Off, &tree), Off);
    let mut worker = crate::run::factory::new(driver, frame, crate::file_run::factory::new);
    let mut work = worker_tests::projections(&[&[41]]);
    let source = 0.into();
    let shape = worker_tests::worker_shape(&[("entity", CellKind::Node)]);
    worker.seed(source, TestTable::from_rows(&shape, &[&[13]]));
    {
        let mut outer = worker.restricted_frame();
        {
            let mut nested = outer.restricted_frame();
            nested.seed(source, TestTable::from_rows(&shape, &[&[29]]));
            nested.file()(&mut work.input, &mut work.context)
                .run(&work.plan, work.node)
                .unwrap();
            let NodeTable::Materialized(output) = nested.table(work.node) else {
                panic!("the projection must read the seeded producer")
            };
            assert_eq!(output.rows_as_words(), [[expected]]);
            assert_eq!(nested.counts().step_runs, 1_u64.into());
        }
        assert!(matches!(outer.table(work.node), NodeTable::Absent));
    }
    let NodeTable::Materialized(seed) = worker.table(source) else {
        panic!("the request seed must outlive both restrictions")
    };
    assert_eq!(seed.rows_as_words(), [[expected]]);
    worker.request_ended();
    assert!(matches!(worker.table(source), NodeTable::Absent));
}

/// Keep the first seed instead of overwriting an already populated node.
struct FirstSeed<F>(F);
impl<F: FrameOwnerServicePort> ObservationServicePort for FirstSeed<F> {
    type Kit = F::Kit;
    fn operation_observer(&self) -> &Self::Kit {
        self.0.operation_observer()
    }
}

impl<F: FrameOwnerServicePort> FrameOwnerServicePort for FirstSeed<F> {
    fn restricted_frame<'a>(
        &'a mut self,
    ) -> impl FrameOwnerServicePort<Store = Self::Store, Kit = Self::Kit> + 'a
    where
        Self::Store: 'a,
    {
        FirstSeed(self.0.restricted_frame())
    }

    type Store = F::Store;
    fn view(&self) -> FrameLoan<&FileBuffers<F::Store>> {
        self.0.view()
    }
    fn lend(&mut self) -> FrameLoan<&mut FileBuffers<F::Store>> {
        self.0.lend()
    }
}

impl<S: Tables, F: FrameOwnerServicePort<Store = S>> WorkerFrameServicePort<S> for FirstSeed<F> {
    fn seed(&mut self, node: PlanNodeId, value: S::Table) {
        if matches!(self.0.rows(node), NodeRows::Absent) {
            self.0.seed(node, value);
        } else {
            self.0.writes().release(value);
        }
    }

    fn writes<'loan>(&'loan mut self) -> impl WorkerWriteServicePort<Store = S> + 'loan
    where
        S: 'loan,
    {
        self.0.writes()
    }

    fn counts(&self) -> RunCounts {
        self.0.counts()
    }

    fn rows(&self, node: PlanNodeId) -> NodeRows<S::Reader<'_>> {
        self.0.rows(node)
    }

    fn table(&self, node: PlanNodeId) -> NodeTable<S::Table> {
        self.0.table(node)
    }

    fn set_coloring(&mut self, coloring: FrameColoring) {
        self.0.set_coloring(coloring);
    }

    fn ended(&mut self) {
        self.0.ended();
    }

    fn clear_file_memo(&mut self) {
        self.0.clear_file_memo();
    }

    fn request_ended(&mut self) {
        self.0.request_ended();
    }

    fn protect(&mut self, nodes: &[PlanNodeId]) {
        self.0.protect(nodes);
    }

    fn release_frame_nodes(&mut self, nodes: &[PlanNodeId]) {
        self.0.release_frame_nodes(nodes);
    }

    fn word_slot<'a>(
        &'a mut self,
        slot: &'a S::Validated,
    ) -> WordBindingSlot<impl FnOnce(WordMap) + 'a>
    where
        S: 'a,
    {
        self.0.word_slot(slot)
    }
}

#[test]
fn forgetting_the_inner_guard_keeps_the_outer_frame_suspended() {
    let mut work = worker_tests::projections(&[&[11]]);
    assert!(matches!(
        test_worker::execute(&mut work),
        Ok(NodeTable::Materialized(_))
    ));
    {
        let mut outer = work.worker.restricted_frame();
        // Model an abandoned inner scope without running its restoration.
        let mut inner = ManuallyDrop::new(outer.restricted_frame());
        worker_tests::publisher(&test_worker::evaluator(Off), inner.frame_mut()).install(
            work.node,
            Publication(NodeTable::Empty),
            StepScope::PerFile,
        );
    }
    assert!(work.worker.frame().suspended.is_empty());
    assert_eq!(work.worker.table(work.node), NodeTable::Empty);
    {
        let next = work.worker.restricted_frame();
        assert!(matches!(next.table(work.node), NodeTable::Absent));
    }
    assert!(work.worker.frame().suspended.is_empty());
    assert_eq!(work.worker.table(work.node), NodeTable::Empty);
}

#[test]
fn a_saturated_restriction_depth_cannot_authorize_restoration() {
    let mut work = worker_tests::projections(&[&[11]]);
    assert!(matches!(
        test_worker::execute(&mut work),
        Ok(NodeTable::Materialized(_))
    ));
    work.worker
        .frame_mut()
        .scratch
        .prefix
        .get_or_insert_default()
        .suspended_depth
        .0 = u32::MAX - 1;
    {
        let mut older = work.worker.restricted_frame();
        let mut newer = older.restricted_frame();
        worker_tests::publisher(&test_worker::evaluator(Off), newer.frame_mut()).install(
            work.node,
            Publication(NodeTable::Empty),
            StepScope::PerFile,
        );
    }
    assert!(work.worker.frame().suspended.is_empty());
    assert_eq!(work.worker.table(work.node), NodeTable::Empty);
    assert_eq!(
        work.worker
            .frame()
            .scratch
            .prefix
            .as_ref()
            .unwrap()
            .suspended_depth
            .0,
        u32::MAX
    );
}

#[test]
fn swapping_whole_loans_keeps_restoration_with_the_borrowed_worker() {
    let mut first = worker_tests::projections(&[&[11]]);
    let mut second = worker_tests::projections(&[&[29]]);
    let shape = worker_tests::worker_shape(&[("entity", CellKind::Node)]);
    let expected = |word| NodeTable::Materialized(TestTable::from_rows(&shape, &[&[word]]));
    assert_eq!(test_worker::execute(&mut first).unwrap(), expected(11));
    assert_eq!(test_worker::execute(&mut second).unwrap(), expected(29));
    let seed = PlanNodeId::from(3);
    {
        let mut left = first.worker.restricted_frame();
        let mut right = second.worker.restricted_frame();
        assert_eq!(left.table(first.node), NodeTable::Absent);
        assert_eq!(right.table(second.node), NodeTable::Absent);
        std::mem::swap(&mut left, &mut right);
        left.seed(seed, TestTable::from_rows(&shape, &[&[37]]));
        right.seed(seed, TestTable::from_rows(&shape, &[&[43]]));
    }
    assert_eq!(first.worker.table(first.node), expected(11));
    assert_eq!(second.worker.table(second.node), expected(29));
    assert_eq!(first.worker.table(seed), expected(43));
    assert_eq!(second.worker.table(seed), expected(37));
}

#[test]
fn swapping_same_depth_buffers_keeps_the_suspended_tables_with_their_store() {
    let mut first = worker_tests::projections(&[&[11]]);
    let mut second = worker_tests::projections(&[&[29]]);
    let shape = worker_tests::worker_shape(&[("entity", CellKind::Node)]);
    let expected = |word| NodeTable::Materialized(TestTable::from_rows(&shape, &[&[word]]));
    assert_eq!(test_worker::execute(&mut first).unwrap(), expected(11));
    assert_eq!(test_worker::execute(&mut second).unwrap(), expected(29));
    let seed = PlanNodeId::from(3);
    {
        let mut left = first.worker.restricted_frame();
        let mut right = second.worker.restricted_frame();
        left.seed(seed, TestTable::from_rows(&shape, &[&[37]]));
        right.seed(seed, TestTable::from_rows(&shape, &[&[43]]));
        std::mem::swap(left.frame_mut(), right.frame_mut());
        assert_eq!(left.table(seed), expected(43));
        assert_eq!(right.table(seed), expected(37));
    }
    assert_eq!(first.worker.table(first.node), expected(29));
    assert_eq!(second.worker.table(second.node), expected(11));
    assert_eq!(first.worker.table(seed), expected(43));
    assert_eq!(second.worker.table(seed), expected(37));
}
