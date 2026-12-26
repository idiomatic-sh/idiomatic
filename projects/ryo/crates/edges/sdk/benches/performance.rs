//! Replay runner for `idiomatic-sh-ryo-sdk`.

use instrumentation::Instruments;
use ryo::query::{
    BatchBytes, BatchPath, ProfileRecording, RunEntryServicePort, RunRequest, SourceFile,
};
use ryo_engine::execute::interface::ExecuteServicePort;
use ryo_engine::execute::types::{FileHits, FileInput};
use ryo_language::connection::errors::WalkError;
use ryo_language::{KindBits, Offset};
use ryo_operators::direct_match::schema::{
    DirectHit, ExecutionProfile, NodeIdentity, RuleOrdinal,
};
use ryo_replay::{Capture, OperationId, OracleChecks, Preparation, ReplayCase, ReplayError, Suite};
use std::io;
use std::path::Path;
use std::str;

/// Deterministic execution engine double used by SDK replay workloads.
struct ReplayEngine;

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

/// Replay case exercising `RunEntryServicePort::run`.
struct RunEntryReplay;

/// Prepared state for `RunEntryReplay`.
struct PreparedRunEntry<W> {
    /// SDK query-execution entry under replay.
    worker: W,
    /// Batch execution request replayed on each iteration.
    request: RunRequest,
}

impl<I: Instruments, W: RunEntryServicePort + 'static> ReplayCase<I, W> for RunEntryReplay {
    const OPERATION: OperationId = OperationId::new("sdk.run");
    type Prepared = PreparedRunEntry<W>;
    type Expected = usize;
    type Output<'a> = usize;

    fn prepare(
        capture: &Capture,
        kit: W,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let input_bytes = capture.file("sample.txt")?.to_vec();
        let expected_bytes = capture.file("answer.txt")?;
        let expected: usize = str::from_utf8(expected_bytes)
            .map_err(|err| ReplayError::new(format!("non-UTF-8 expected count: {err}")))?
            .trim()
            .parse()
            .map_err(|err| ReplayError::new(format!("invalid expected count: {err}")))?;
        let request = RunRequest {
            files: vec![SourceFile {
                path: BatchPath(String::from("sample.txt")),
                source: BatchBytes(input_bytes),
            }],
            recording: ProfileRecording::On,
        };
        Ok(Preparation {
            prepared: PreparedRunEntry {
                worker: kit,
                request,
            },
            expected,
        })
    }

    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        match state.worker.run(state.request.clone()) {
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

fn main() -> Result<(), ReplayError> {
    let manifest = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/sdk/small/case.toml");
    let mut suite = Suite::from_env(io::stdout())?;
    suite.run_with::<RunEntryReplay, _>(&manifest, |kit| {
        let workflow = ryo_query::factory::new(ReplayEngine, kit);
        ryo::factory::new(workflow)
    })?;
    suite.finish()
}
