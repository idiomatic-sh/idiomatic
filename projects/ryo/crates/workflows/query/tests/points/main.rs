//! Integration proof witnessing `QueryUseCase` and verifying recorded instrumentation points.

use instrumentation::recording::Recorder;
use ryo_query::inbound::use_cases::query::errors::QueryError;
use ryo_query::inbound::use_cases::query::interface::QueryUseCase;
use ryo_query::inbound::use_cases::query::types::{QueryReport, QueryRequest};
use std::thread;

#[path = "../support/runtime/factory.rs"]
mod runtime;

/// Witness wrapper implementing every public entry trait of `ryo_query`.
struct Measured<U>(U);

impl<U: QueryUseCase> QueryUseCase for Measured<U> {
    fn query(&mut self, request: QueryRequest) -> Result<QueryReport, QueryError> {
        self.0.query(request)
    }
}

#[test]
fn query_entry_records_run_point_and_refuses_empty_batch() {
    let recorder = Recorder::default();
    let mut workflow = Measured(match runtime::workflow_with(recorder.clone()) {
        Ok(workflow) => workflow,
        Err(err) => panic!("workflow setup failed: {err}"),
    });
    let report = match workflow.query(runtime::profiled_request()) {
        Ok(report) => report,
        Err(err) => panic!("profiled batch failed: {err}"),
    };
    assert_eq!(report.files.len(), 1);
    assert_eq!(
        workflow.query(runtime::empty_request()),
        Err(QueryError::EmptyFiles)
    );

    let snapshot = match recorder.snapshot() {
        Ok(snapshot) => snapshot,
        Err(err) => panic!("recorder snapshot failed: {err:?}"),
    };
    let points = &snapshot.threads[&thread::current().id()].points;
    assert_eq!(points["query.run"].calls, 2);
}
