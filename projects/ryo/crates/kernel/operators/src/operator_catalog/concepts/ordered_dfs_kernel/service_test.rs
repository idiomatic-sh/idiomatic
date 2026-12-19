//! Check the selected recorder and worker scratch on retries.
use super::interface::OrderedDfsKernelServicePort;
use super::interface::OrderedDfsKernelSessionServicePort as _;
use crate::kernels::concepts::composite_probe::types::CompositeProbeReader;
use crate::kernels::concepts::traversal_binding::types::OrderedLoan;
use crate::operator_catalog::collections::operators::ordered_dfs::types::Walk;
use crate::operator_catalog::collections::operators::project::types::ProjectWriter;
use crate::operator_catalog::concepts::paired_columns::interface::PairedColumnsServicePort;
use crate::operator_catalog::concepts::paired_columns::service_test as pairs;
use crate::operator_catalog::errors::{NoColumnNamedFault, OperatorFault};
use crate::operator_catalog::types::OrderedDfsArguments;
use crate::run::service_test::ScanRecorder;
use crate::test_tables::{TestTable, TestWriter};
use instrumentation::Off;
use instrumentation::recording::Recorder;
use ryo_table::table::schema::Shape;
use ryo_table::table_write::interface::TableWriteServicePort;

fn check<'a, B, C>(worker: &'a B, loan: OrderedLoan<'a, C>, roots: &Shape, edges: &Shape)
where
    B: OrderedDfsKernelServicePort<Kit = ScanRecorder>,
    C: PairedColumnsServicePort<'a, 0, Writer: TableWriteServicePort> + 'a,
{
    let mut kernel = B::Session::from((worker, loan));
    assert_eq!(worker.observer().scope, "walk");
    assert!(std::ptr::eq(kernel.recorder(), worker.observer()));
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
    assert!(std::ptr::eq(kernel.recorder(), worker.observer()));
}

#[test]
fn reuses_the_open_pair_after_a_missing_root() {
    let roots = crate::test_dispatch::numeric_shape(1);
    let edges = crate::test_dispatch::numeric_shape(4);
    let mut writer = TestWriter::new(&crate::test_dispatch::numeric_shape(5));
    let kit = Recorder::default();
    let columns = Recorder::default();
    let worker = crate::operator_catalog::concepts::paired_columns::factory::new(
        ScanRecorder {
            scope: "paired columns",
            events: columns.clone(),
        },
        crate::operator_catalog::concepts::ordered_match_groups::factory::new(
            Off,
            crate::operator_catalog::concepts::ordered_match_keys::factory::new(Off),
        ),
        crate::run::concepts::row_groups::factory::new(Off, ProjectWriter::default()),
        CompositeProbeReader::default(),
    );
    let root_table = TestTable::from_rows(&roots, &[&[9]]);
    let edge_table = TestTable::from_rows(&edges, &[&[9, 8, 7, 1]]);
    let left = root_table.reader();
    let right = edge_table.reader();
    let mut walk = Walk {
        ordered: Vec::with_capacity(1),
        ..Walk::default()
    };
    let storage = walk.ordered.as_ptr();
    let pair = pairs::open(&worker, &left, &right, [], &mut writer);
    check(
        &super::factory::new(ScanRecorder {
            scope: "walk",
            events: kit.clone(),
        }),
        OrderedLoan::from((pair, &mut walk)),
        &roots,
        &edges,
    );
    assert_eq!(walk.ordered.len(), 1);
    assert_eq!(walk.ordered.as_ptr(), storage);
    assert_eq!(walk.outgoing.len(), 1);
    let snapshot = kit.snapshot().unwrap();
    let points = &snapshot.threads[&std::thread::current().id()].points;
    let write =
        "ryo_operators::operator_catalog::concepts::ordered_dfs_kernel::service::write_ordered_dfs";
    assert_eq!(points[write].calls, 2);
    assert_eq!(&columns, &crate::run::service_test::Calls(write, 0));
    assert_eq!(writer.finish().rows_as_words(), [[9, 9, 8, 7, 0]]);
}
