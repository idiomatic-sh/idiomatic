//! Replay workload for `QueryUseCase`.

use instrumentation::Instruments;
use ryo_engine::execute::interface::ExecuteServicePort;
use ryo_engine::execute::types::{FileHits, FileInput};
use ryo_language::connection::errors::WalkError;
use ryo_language::{KindBits, Offset};
use ryo_operators::direct_match::schema::{
    DirectHit, ExecutionProfile, NodeIdentity, RuleOrdinal,
};
use ryo_query::inbound::use_cases::query::interface::QueryUseCase;
use ryo_query::inbound::use_cases::query::types::{
    BatchBytes, BatchPath, ProfileRecording, QueryRequest, SourceFile,
};
use ryo_replay::{Capture, OperationId, OracleChecks, Preparation, ReplayCase, ReplayError};
use std::str;

/// Deterministic execution engine double used by query replay workloads.
pub(crate) struct ReplayEngine;

/// Construct the deterministic replay execution engine.
pub(crate) fn stub_engine() -> ReplayEngine {
    ReplayEngine
}

impl ExecuteServicePort for ReplayEngine {
    fn new_profile(&self) -> ExecutionProfile {
        ExecutionProfile::default()
    }

    fn execute(&mut self, file: FileInput<'_>) -> Result<FileHits, WalkError> {
        if <&[u8]>::from(file.source).is_empty() {
            return Err(WalkError::Rejected);
        }
        Ok(FileHits {
            hits: vec![DirectHit {
                rule: RuleOrdinal(0),
                id: NodeIdentity {
                    start: Offset::from(0_u32),
                    end: Offset::from(4_u32),
                    kind: KindBits::from(1_u16),
                },
                start: Offset::from(0_u32),
                end: Offset::from(4_u32),
            }],
        })
    }

    fn execute_profiled(
        &mut self,
        file: FileInput<'_>,
        profile: &mut ExecutionProfile,
    ) -> Result<FileHits, WalkError> {
        profile.files_seen.0 += 1;
        self.execute(file)
    }
}

/// Replay case exercising `QueryUseCase::query`.
pub(crate) struct QueryReplay;

/// Prepared state for `QueryReplay`.
pub(crate) struct PreparedQuery<W> {
    /// Query workflow under replay.
    worker: W,
    /// Batch request replayed on each iteration.
    request: QueryRequest,
}

impl<I: Instruments, W: QueryUseCase + 'static> ReplayCase<I, W> for QueryReplay {
    const OPERATION: OperationId = OperationId::new("query");
    type Prepared = PreparedQuery<W>;
    type Expected = usize;
    type Output<'a> = usize;

    fn prepare(
        capture: &Capture,
        kit: W,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let input_bytes = capture.file("sample.txt")?.to_vec();
        let expected_bytes = capture.file("answer.txt")?;
        let expected_text = str::from_utf8(expected_bytes)
            .map_err(|err| ReplayError::new(format!("non-UTF-8 expected finding count: {err}")))?;
        let expected: usize = expected_text
            .trim()
            .parse()
            .map_err(|err| ReplayError::new(format!("invalid expected finding count: {err}")))?;
        let request = QueryRequest {
            files: vec![SourceFile {
                path: BatchPath(String::from("sample.txt")),
                source: BatchBytes(input_bytes),
            }],
            recording: ProfileRecording::On,
        };
        Ok(Preparation {
            prepared: PreparedQuery {
                worker: kit,
                request,
            },
            expected,
        })
    }

    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        match state.worker.query(state.request.clone()) {
            Ok(report) => report.files.len(),
            Err(_) => 0,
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
                Err(ReplayError::new(format!("expected {expected}, got {actual}")))
            },
        );
    }
}
