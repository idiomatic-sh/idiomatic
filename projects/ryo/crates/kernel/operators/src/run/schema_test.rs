//! File results shadow the request memo only while the file is open.
use super::concepts::inputs::service as inputs;
use super::types::{NodeTable, TableHandle};
use crate::run::concepts::evaluate::interface::EvaluateServicePort as _;
use crate::run::types::Publication;
use crate::test_tables::{Store, TestTable};
use crate::worker_frame::interface::WorkerFrameServicePort as _;
use crate::{prepare::types::StepScope, run::types::FileBuffers, test_dispatch};
use instrumentation::recording::Recorder;

#[test]
fn file_empty_shadows_a_nonempty_constant_until_ended() {
    let mut worker = FileBuffers::from(Store::<false>::default());
    let kit = Recorder::default();
    let driver = super::concepts::evaluate::factory::new(kit.clone());
    let node = 4.into();
    let constant = TestTable::from_rows(&test_dispatch::numeric_shape(1), &[&[7]]);
    assert!(matches!(
        inputs::stored(&worker.scratch, node),
        NodeTable::Absent
    ));
    driver.install(
        &mut worker,
        node,
        Publication(NodeTable::Materialized(TableHandle::Owned(constant))),
        StepScope::CrossFile,
    );
    driver.install(
        &mut worker,
        node,
        Publication(NodeTable::Empty),
        StepScope::PerFile,
    );
    assert!(matches!(
        inputs::stored(&worker.scratch, node),
        NodeTable::Empty
    ));
    driver.install(
        &mut worker,
        node,
        Publication(NodeTable::Empty),
        StepScope::PerFile,
    );
    let snapshot = kit.snapshot().expect("both scopes closed");
    let points = &snapshot.threads[&std::thread::current().id()].points;
    let measured = &points["ryo_operators::run::service::install"];
    assert_eq!(measured.calls, 3);
    assert_eq!(measured.outcomes["FirstWrite"], 2);
    assert_eq!(measured.outcomes["Overwritten"], 1);
    worker.ended();
    let NodeTable::Materialized(restored) = inputs::stored(&worker.scratch, node) else {
        panic!("missing constant")
    };
    assert_eq!(restored.as_ref().rows_as_words(), [[7]]);
    worker.request_ended();
    assert!(matches!(
        inputs::stored(&worker.scratch, node),
        NodeTable::Absent
    ));
}
