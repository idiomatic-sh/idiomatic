//! Check the selected recorder and worker scratch on retries.
use super::interface::OrderedDfsKernelServicePort;
use crate::kernels::concepts::paired_binding::interface::PairedBindingServicePort as _;
use crate::operator_catalog::collections::operators::ordered_dfs::types::Walk;
use crate::operator_catalog::errors::{NoColumnNamedFault, OperatorFault};
use crate::operator_catalog::types::OrderedDfsArguments;
use crate::test_tables::{TestTable, TestWriter};
use instrumentation::recording::Recorder;
use instrumentation::{Instruments as _, Off};
use ryo_table::table::schema::Shape;
use ryo_table::table_write::interface::TableWriteServicePort as _;

fn check<'a>(kernel: &mut impl OrderedDfsKernelServicePort<'a>, roots: &Shape, edges: &Shape) {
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
    kernel.recorder().measure("dfs.contract".into(), || ());
}

#[test]
fn reuses_the_open_pair_after_a_missing_root() {
    let roots = crate::test_dispatch::numeric_shape(1);
    let edges = crate::test_dispatch::numeric_shape(4);
    let mut writer = TestWriter::new(&crate::test_dispatch::numeric_shape(5));
    let kit = Recorder::default();
    check(
        &mut super::factory::new(
            crate::test_kernels::worker(ryo_symbols::factory::new(Off), kit.clone()).paired(
                &TestTable::from_rows(&roots, &[&[9]]).reader(),
                &TestTable::from_rows(&edges, &[&[9, 8, 7, 1]]).reader(),
                [],
                &mut writer,
            ),
            &mut Walk::default(),
        ),
        &roots,
        &edges,
    );
    let snapshot = kit.snapshot().unwrap();
    assert_eq!(snapshot.threads[&std::thread::current().id()].points["ryo_operators::kernels::concepts::ordered_dfs_kernel::service::write_ordered_dfs"].calls,2);
    assert_eq!(
        snapshot.threads[&std::thread::current().id()].points["dfs.contract"].calls,
        1
    );
    assert_eq!(writer.finish().rows_as_words(), [[9, 9, 8, 7, 0]]);
}
