//! Replay workload exercising `SchedulerScopedThreadsAdapter` through the workflow composition root.

use crate::inbound::use_cases::query::{ObservedWorkflow, PreparedQuery, QueryReplay};
use instrumentation::Instruments;
use ryo_engine::inbound::use_cases::query::interface::{QueryUseCase, StreamingEnabledServicePort};
use ryo_engine::inbound::use_cases::query::types::{
    BatchBytes, BatchFiles, BatchPath, BatchRequest, FileContextMeta, FileModulePath,
    ProfileRecording, RejectedFilePolicy, SourceFile,
};
use ryo_language::Flag;
use ryo_replay::{Capture, OperationId, OracleChecks, Preparation, ReplayCase, ReplayError};

/// Replay case exercising LPT scoped-thread batch scheduling.
pub(crate) struct SchedulerReplay;

impl<I: Instruments, W: QueryUseCase + 'static> ReplayCase<I, ObservedWorkflow<W>>
    for SchedulerReplay
where
    W::Transport: StreamingEnabledServicePort,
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
        match state.worker.query(BatchRequest {
            program: state.pack.clone(),
            files: BatchFiles::Memory(vec![SourceFile {
                path: BatchPath(String::from("sample.txt")),
                source: BatchBytes(state.input_bytes.clone()),
                meta: FileContextMeta {
                    executable: Flag::Lowered,
                    readable: Flag::Raised,
                    module: FileModulePath(Box::from("")),
                },
            }]),
            additional_files: Vec::new(),
            recording: ProfileRecording::Off,
            rejected_policy: RejectedFilePolicy::ExcludeFromComparison,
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
