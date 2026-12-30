//! Cucumber acceptance step definitions for `query`.

use super::Behavior;
use crate::runtime;
use instrumentation::Off;
use ryo_engine::inbound::use_cases::query::errors::QueryError;
use ryo_engine::inbound::use_cases::query::interface::QueryUseCase as _;
use ryo_engine::inbound::use_cases::query::types::RecordedProfile;

/// Execute a profiled single-file batch through the query workflow.
#[cucumber::when("a batch of source files is queried with profiling enabled")]
fn query_profiled_batch(world: &mut Behavior) {
    world.verdict = Some(runtime::workflow_with(Off).and_then(|wf| {
        let pack = runtime::compile_stub_pack(&wf)?;
        wf.query(runtime::profiled_request(pack))
    }));
}

/// Execute an empty file batch through the query workflow.
#[cucumber::when("an empty batch of source files is queried")]
fn query_empty_batch(world: &mut Behavior) {
    world.verdict = Some(runtime::workflow_with(Off).and_then(|wf| {
        let pack = runtime::compile_stub_pack(&wf)?;
        wf.query(runtime::empty_request(pack))
    }));
}

/// Verify findings and recorded profile counts on the profiled batch report.
#[cucumber::then("batch querying returns findings and a recorded execution profile")]
fn assert_profiled_findings(world: &mut Behavior) {
    let report = match &world.verdict {
        Some(Ok(report)) => report,
        other => {
            assert!(
                other.is_some(),
                "expected Ok(QueryReport) from profiled batch, got None"
            );
            assert!(
                matches!(other, Some(Ok(_))),
                "expected Ok(QueryReport) from profiled batch, got {other:?}"
            );
            return;
        }
    };
    assert_eq!(
        report.files.len(),
        1,
        "profiled batch must return one file finding entry"
    );
    assert!(
        matches!(&report.profile, RecordedProfile::Recorded(profile) if profile.files_seen.0 == 1),
        "profiled batch must record one seen file"
    );
}

/// Verify that an empty file batch is refused with `QueryError::EmptyFiles`.
#[cucumber::then("batch querying refuses the empty batch")]
fn assert_empty_batch_refusal(world: &mut Behavior) {
    assert_eq!(
        world.verdict,
        Some(Err(QueryError::EmptyFiles)),
        "empty batch must be refused with QueryError::EmptyFiles"
    );
}
