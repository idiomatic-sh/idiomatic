//! File results shadow the request memo only while the file is open.
use super::concepts::inputs::service::stored;
use super::types::NodeTable;
use crate::run::concepts::evaluate::interface::OutputInstallation as _;
use crate::run::interface::{WorkerFactory, WorkerFrame as _};
use crate::{
    StepScope, test_dispatch,
    test_tables::{Store, TestTable},
};

#[test]
fn file_empty_shadows_a_nonempty_constant_until_ended() {
    let mut worker = WorkerFactory::open(
        &Store::<false>::default(),
        ryo_table::WorkerShare(1_usize.into()),
    );
    let kit = instrumentation::recording::Recorder::default();
    let driver = crate::RunService::new(
        crate::test_worker::kernels(kit.clone()),
        crate::StopsService::new(crate::FunctionItems::all(), kit.clone()),
        kit.clone(),
    );
    let node = 4.into();
    let constant = TestTable::from_rows(&test_dispatch::numeric_shape(1), &[&[7]]);
    assert!(matches!(stored(&worker, node), NodeTable::Absent));
    driver.install(
        &mut worker,
        node,
        NodeTable::Materialized(super::types::TableHandle::Owned(constant)),
        StepScope::CrossFile,
    );
    driver.install(&mut worker, node, NodeTable::Empty, StepScope::PerFile);
    assert!(matches!(stored(&worker, node), NodeTable::Empty));
    driver.install(&mut worker, node, NodeTable::Empty, StepScope::PerFile);
    let snapshot = kit.snapshot().expect("both scopes closed");
    let points = &snapshot.threads[&std::thread::current().id()].points;
    let measured = &points["ryo_operators::run::service::install"];
    assert_eq!(measured.calls, 3);
    assert_eq!(measured.outcomes["FirstWrite"], 2);
    assert_eq!(measured.outcomes["Overwritten"], 1);
    worker.ended();
    let NodeTable::Materialized(restored) = stored(&worker, node) else {
        panic!("missing constant")
    };
    assert_eq!(restored.as_ref().rows_as_words(), [[7]]);
    worker.request_ended();
    assert!(matches!(stored(&worker, node), NodeTable::Absent));
}
