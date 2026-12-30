//! Replay workload exercising `SchedulerScopedThreadsAdapter` through the workflow composition root.

use crate::inbound::use_cases::query::{ObservedWorkflow, PreparedQuery, QueryReplay};
use instrumentation::Instruments;
use ryo_engine::inbound::use_cases::query::interface::QueryUseCase;
use ryo_engine::inbound::use_cases::query::types::{
    BatchBytes, BatchPath, ProfileRecording, QueryRequest, SourceFile,
};
use ryo_replay::{Capture, OperationId, OracleChecks, Preparation, ReplayCase, ReplayError};

/// Replay case exercising LPT scoped-thread batch scheduling.
pub(crate) struct SchedulerReplay;

impl<I: Instruments, W: QueryUseCase + 'static> ReplayCase<I, ObservedWorkflow<W>>
    for SchedulerReplay
{
    const OPERATION: OperationId = OperationId::new("query.scheduler");
    type Prepared = PreparedQuery<ObservedWorkflow<W>>;
    type Expected = usize;
    type Output<'a> = usize;

    fn prepare(
        capture: &Capture,
        kit: ObservedWorkflow<W>,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        <QueryReplay as ReplayCase<I, ObservedWorkflow<W>>>::prepare(capture, kit)
    }

    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        match state.worker.query(QueryRequest {
            program: state.pack.clone(),
            files: vec![SourceFile {
                path: BatchPath(String::from("sample.txt")),
                source: BatchBytes(state.input_bytes.clone()),
            }],
            recording: ProfileRecording::Off,
        }) {
            Ok(report) => report.files.iter().map(|file| file.hits.len()).sum(),
            Err(_) => 0_usize,
        }
    }

    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        checks.check(
            "findings",
            if actual == *expected {
                Ok(())
            } else {
                Err(ReplayError::new(format!(
                    "expected {expected}, got {actual}"
                )))
            },
        );
    }
}
