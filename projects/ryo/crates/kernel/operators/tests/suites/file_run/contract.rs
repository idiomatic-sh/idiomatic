//! A failed request and its retry must share the selected recorder and keep producer spans distinct.
use crate::producer;
use instrumentation::recording::Recorder;
use ryo_operators::file_run::interface::FileSessionServicePort as _;
use ryo_operators::operator_catalog::errors::OperatorFault;
use ryo_operators::run::interface::RunServicePort as _;
use ryo_operators::run::types::NodeTable;
use ryo_operators::worker_frame::interface::WorkerFrameServicePort as _;

#[test]
fn root_records_failures_and_retries_without_recounting_nested_requests() {
    let kit = Recorder::default();
    let mut work = producer::projection(kit.clone(), 8, true);
    {
        let mut file = work.worker.file()(&mut work.input, &mut work.context);
        assert_eq!(
            file.run(&work.plan, u32::MAX.into()),
            Err(OperatorFault::NotRun)
        );
        assert_eq!(file.run(&work.plan, work.node), Ok(()));
        assert_eq!(file.run(&work.plan, work.node), Ok(()));
    }
    let NodeTable::Materialized(table) = work.worker.table(work.node) else {
        panic!("expected a materialized projection")
    };
    assert_eq!(table.rows_as_words(), [[7], [4], [6]]);
    let snapshot = kit.snapshot().unwrap();
    let points = &snapshot.threads[&std::thread::current().id()].points;
    assert_eq!(points["operators.worker.run"].calls, 3);
    assert_eq!(points["operators.run"].calls, 4);
    assert_eq!(points["operators.run"].counts["rows_out"], 9);
}
