//! Test composition support for `ryo_query` BDD, points, and replay suites.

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

/// Deterministic engine double returning one hit per non-empty file.
struct StubEngine;

impl ExecuteServicePort for StubEngine {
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

/// Build a profiled single-file batch request.
pub(crate) fn profiled_request() -> QueryRequest {
    QueryRequest {
        files: vec![SourceFile {
            path: BatchPath(String::from("sample.txt")),
            source: BatchBytes(b"body".to_vec()),
        }],
        recording: ProfileRecording::On,
    }
}

/// Build an empty batch request.
pub(crate) fn empty_request() -> QueryRequest {
    QueryRequest {
        files: Vec::new(),
        recording: ProfileRecording::Off,
    }
}

/// Build the query workflow wired with caller-supplied instrumentation.
pub(crate) fn workflow_with(kit: impl Instruments) -> impl QueryUseCase {
    ryo_query::factory::new(StubEngine, kit)
}
