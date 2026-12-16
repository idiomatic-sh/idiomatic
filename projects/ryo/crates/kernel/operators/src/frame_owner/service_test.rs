//! Observe the supplied frame across file and request boundaries.
use super::interface::FrameOwnerServicePort;
use super::types::{FrameLoan, FrameView};
use crate::run::service_test::Calls;
use crate::run::types::{NodeRows, NodeTable, WordBindingSlot};
use crate::steps::types::PlanNodeId;
use crate::test_dispatch;
use crate::test_tables::{Store, TestTable};
use crate::worker_frame::interface::WorkerFrameServicePort as _;
use crate::worker_write::interface::WorkerWriteServicePort as _;
use instrumentation::Off;
use instrumentation::recording::Recorder;
use ryo_table::fill_writer::interface::FillWriterServicePort;
use ryo_table::row_lookup::types::IndexSpare;
use ryo_table::stored_read::interface::StoredReadServicePort as _;
use ryo_table::table::interface::TableServicePort as _;
use ryo_table::table::schema::Shape;
use ryo_table::table::types::{CellKind, CellWord, ShapeColumn, WordRenumbering};
use ryo_table::table_fill::interface::TableFillServicePort as _;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as _;

/// The complete table expected at one node, including shape and row order.
#[derive(Debug)]
struct ExpectedNode(PlanNodeId, NodeTable<TestTable>);

impl PartialEq<ExpectedNode> for FrameView<'_, Store> {
    fn eq(&self, other: &ExpectedNode) -> bool {
        NodeTable::from((self.0, other.0)) == other.1
    }
}

impl PartialEq<ExpectedNode> for FrameLoan<'_, Store> {
    fn eq(&self, other: &ExpectedNode) -> bool {
        NodeTable::from((&*self.0, other.0)) == other.1
    }
}

/// Compare a borrowed reader to the same independent rows as a retained table.
/// An empty result and an absent node have different meanings to the planner.
impl PartialEq<NodeTable<TestTable>> for NodeRows<'_, Store> {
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

fn check(service: &mut impl FrameOwnerServicePort<Store = Store, Kit = Recorder>) {
    let node = 0.into();
    let shape = test_dispatch::numeric_shape(1);
    let absent = ExpectedNode(node, NodeTable::Absent);
    let seeded = ExpectedNode(
        node,
        NodeTable::Materialized(TestTable::from_rows(&shape, &[&[37]])),
    );
    assert_eq!(service.view(), absent);
    assert_eq!(service.lend(), absent);
    assert_eq!(service.rows(node), NodeTable::Absent);
    assert_eq!(service.table(node), NodeTable::Absent);
    service.seed(node, TestTable::from_rows(&shape, &[&[37]]));
    assert_eq!(service.lend(), seeded);
    assert_eq!(service.rows(node), seeded.1);
    assert_eq!(service.table(node), seeded.1);
    service.ended();
    assert_eq!(service.view(), seeded);
    assert_eq!(
        service.operation_observer(),
        &Calls("operators.worker.frame", 1)
    );

    let symbols = Shape::from(vec![ShapeColumn {
        name: String::from("name").into(),
        kind: CellKind::Symbol,
    }]);
    let prepared = service.writes().prepare(&symbols);
    let mut fill = service.writes().write_filled(&prepared);
    fill.column(vec![1.into(), 0.into(), 1.into()]);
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
    let tables = ryo_table::factory::new(Off, IndexSpare::default());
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
    service.request_ended();
    assert_eq!(service.rows(node), NodeTable::Absent);
    assert_eq!(service.table(node), NodeTable::Absent);
    assert_eq!(service.view(), absent);
    assert_eq!(service.lend(), absent);
}

#[test]
fn frame_loans_observe_the_same_seed_until_request_end() {
    let kit = Recorder::default();
    check(&mut super::factory::new(Store::default(), kit.clone()));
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
    let mut left = super::factory::new(Store::<false>::default(), first.clone());
    let mut right = super::factory::new(Store::default(), second.clone());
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
    let mut frame = super::factory::new(Store::<false>::default(), Off);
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
