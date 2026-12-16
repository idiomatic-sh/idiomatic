//! Check the selected recorder and worker scratch on retries.
use super::interface::OrderedDfsKernelServicePort;
use super::schema::EdgeVisit;
use crate::operator_catalog::collections::operators::ordered_dfs::types::Walk;
use crate::operator_catalog::concepts::columns::interface::ColumnsServicePort as _;
use crate::operator_catalog::concepts::columns::service_test::{self as pairs, ScanRecorder};
use crate::operator_catalog::concepts::row_write::schema::ProjectedRow;
use crate::operator_catalog::errors::{NoColumnNamedFault, OperatorFault};
use crate::operator_catalog::types::OrderedDfsArguments;
use crate::test_tables::{TestTable, TestWriter};
use instrumentation::Off;
use instrumentation::recording::Recorder;
use ryo_table::table::schema::Shape;
use ryo_table::table::types::CellKind;
use ryo_table::table_columns::interface::TableColumnsServicePort as _;
use ryo_table::table_write::interface::TableWriteServicePort as _;

fn check<'a>(
    kernel: &mut impl OrderedDfsKernelServicePort<'a, Kit = ScanRecorder>,
    expected: &ScanRecorder,
    roots: &Shape,
    edges: &Shape,
) {
    assert_eq!(kernel.recorder().scope, "walk");
    assert!(std::ptr::eq(kernel.recorder(), expected));
    let args = OrderedDfsArguments {
        from: 0.into(),
        edges: 1.into(),
        root: "0".to_owned().into(),
        source: "0".to_owned().into(),
        destination: "1".to_owned().into(),
        edge: "2".to_owned().into(),
        order: "3".to_owned().into(),
        keys: vec![],
        output: "visit".to_owned().into(),
    };
    let missing = Shape::from(Vec::new());
    assert_eq!(
        kernel.write_ordered_dfs(&args, &missing, edges),
        Err(OperatorFault::NoColumnNamed(Box::new(NoColumnNamedFault {
            name: args.root.clone(),
            shape: missing
        })))
    );
    assert_eq!(kernel.write_ordered_dfs(&args, roots, edges), Ok(()));
}

#[test]
fn reuses_the_open_pair_after_a_missing_root() {
    let roots = crate::test_dispatch::numeric_shape(1);
    let edges = crate::test_dispatch::numeric_shape(4);
    let mut writer = TestWriter::new(&crate::test_dispatch::numeric_shape(5));
    let kit = Recorder::default();
    let worker = crate::operator_catalog::concepts::columns::factory::new(
        ScanRecorder {
            scope: "walk",
            events: kit.clone(),
        },
        crate::operator_catalog::concepts::ordered_match_groups::factory::new(
            Off,
            crate::operator_catalog::concepts::ordered_match_keys::factory::new(Off),
        ),
        crate::run::concepts::row_groups::factory::new(Off),
    );
    let root_table = TestTable::from_rows(&roots, &[&[9]]);
    let edge_table = TestTable::from_rows(&edges, &[&[9, 8, 7, 1]]);
    let left = root_table.reader();
    let right = edge_table.reader();
    let pair = pairs::open(&worker, &left, &right, [], &mut writer);
    let selected = pair.recorder();
    check(
        &mut super::factory::new(pair, &mut Walk::default()),
        selected,
        &roots,
        &edges,
    );
    let snapshot = kit.snapshot().unwrap();
    let points = &snapshot.threads[&std::thread::current().id()].points;
    let write =
        "ryo_operators::operator_catalog::concepts::ordered_dfs_kernel::service::write_ordered_dfs";
    assert_eq!(points[write].calls, 2);
    assert_eq!(writer.finish().rows_as_words(), [[9, 9, 8, 7, 0]]);
}

#[test]
fn visit_width_preserves_root_and_edge_fields_despite_short_or_long_kind_lists() {
    let roots = TestTable::from_rows(&crate::test_dispatch::numeric_shape(2), &[&[7, 9]]);
    let reader = roots.reader();
    let visit = EdgeVisit {
        row: 0.into(),
        roots: &[reader.column(0.into()), reader.column(1.into())],
        source: 9.into(),
        destination: 8.into(),
        edge: 4.into(),
        sequence: 3.into(),
    };
    let short = ProjectedRow::from((&visit, [CellKind::File, CellKind::Node].as_slice()));
    assert_eq!(short.kinds.len(), short.values.len());
    assert_eq!(
        short.kinds.collect::<Vec<_>>(),
        [
            CellKind::File,
            CellKind::Node,
            CellKind::Number,
            CellKind::Number,
            CellKind::Number,
            CellKind::Number
        ]
    );
    assert_eq!(
        short.values.map(u64::from).collect::<Vec<_>>(),
        [7, 9, 9, 8, 4, 3]
    );
    let long = ProjectedRow::from((&visit, [CellKind::Node; 7].as_slice()));
    assert_eq!(long.kinds.len(), long.values.len());
    assert_eq!(long.kinds.collect::<Vec<_>>(), [CellKind::Node; 6]);
    assert_eq!(
        long.values.map(u64::from).collect::<Vec<_>>(),
        [7, 9, 9, 8, 4, 3]
    );
}
