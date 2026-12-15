//! File results shadow the request memo only while the file is open.
use super::concepts::inputs::service as inputs;
use super::service;
use super::types::{NodeTable, TableHandle};
use crate::run::concepts::evaluate::interface::EvaluateServicePort as _;
use crate::test_tables::{Store, TestTable};
use crate::{FileBuffers, FunctionItems, RunService, StepScope, StopsService, test_dispatch};
use instrumentation::Off;
use instrumentation::recording::Recorder;

#[test]
fn file_empty_shadows_a_nonempty_constant_until_ended() {
    let mut worker = FileBuffers::from(Store::<false>::default());
    let kit = Recorder::default();
    let driver = RunService::new(
        crate::test_worker::kernels(ryo_symbols::factory::new(Off), kit.clone()),
        StopsService::new(
            FunctionItems::all(),
            crate::builder::prefix(kit.clone(), &crate::builder::empty_tree()),
            kit.clone(),
        ),
        kit.clone(),
    );
    let node = 4.into();
    let constant = TestTable::from_rows(&test_dispatch::numeric_shape(1), &[&[7]]);
    assert!(matches!(inputs::stored(&worker, node), NodeTable::Absent));
    driver.install(
        &mut worker,
        node,
        NodeTable::Materialized(TableHandle::Owned(constant)),
        StepScope::CrossFile,
    );
    driver.install(&mut worker, node, NodeTable::Empty, StepScope::PerFile);
    assert!(matches!(inputs::stored(&worker, node), NodeTable::Empty));
    driver.install(&mut worker, node, NodeTable::Empty, StepScope::PerFile);
    let snapshot = kit.snapshot().expect("both scopes closed");
    let points = &snapshot.threads[&std::thread::current().id()].points;
    let measured = &points["ryo_operators::run::service::install"];
    assert_eq!(measured.calls, 3);
    assert_eq!(measured.outcomes["FirstWrite"], 2);
    assert_eq!(measured.outcomes["Overwritten"], 1);
    service::ended(&mut worker);
    let NodeTable::Materialized(restored) = inputs::stored(&worker, node) else {
        panic!("missing constant")
    };
    assert_eq!(restored.as_ref().rows_as_words(), [[7]]);
    service::request_ended(&mut worker);
    assert!(matches!(inputs::stored(&worker, node), NodeTable::Absent));
}
