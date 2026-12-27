//! Test composition support for `ryo_query` BDD, points, and replay suites.

use instrumentation::Instruments;
use ryo_engine::execute::interface::ExecuteServicePort;
use ryo_engine::execute::types::{FileHits, FileInput};
use ryo_language::connection::errors::WalkError;
use ryo_language::{KindBits, Offset, SyntaxAcceptance};
use ryo_operators::compare::schema::{ExtractProgram, ExtractedRow};
use ryo_operators::direct_match::schema::{
    DirectHit, ExecutionProfile, ExtractPlan, FileExecutionOutcome, NodeIdentity, ProfileSink,
    RuleOrdinal,
};
use ryo_query::inbound::use_cases::query::interface::QueryUseCase;
use ryo_query::inbound::use_cases::query::types::{
    BatchBytes, BatchPath, ProfileRecording, QueryRequest, SourceFile,
};

/// Deterministic engine double returning one hit per non-empty file.
struct StubEngine;

impl ExecuteServicePort for StubEngine {
    fn new_profile(&self) -> ExecutionProfile {
        ExecutionProfile::empty()
    }

    fn execute(&mut self, file: FileInput<'_>) -> Result<FileHits, WalkError> {
        if <&[u8]>::from(file.source).is_empty() {
            return Err(WalkError::Rejected);
        }
        Ok(FileHits {
            hits: vec![DirectHit {
                rule: RuleOrdinal(0_usize),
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
        profile.files_seen.0 += 1_usize;
        self.execute(file)
    }

    fn extract_rows(
        &mut self,
        _extract: &ExtractProgram,
        file: FileInput<'_>,
        _out: &mut Vec<ExtractedRow>,
    ) -> Result<(), WalkError> {
        if <&[u8]>::from(file.source).is_empty() {
            return Err(WalkError::Rejected);
        }
        Ok(())
    }

    fn execute_and_extract(
        &mut self,
        _extract: ExtractPlan<'_>,
        file: FileInput<'_>,
        profile: ProfileSink<'_>,
        _rows_out: &mut Vec<ExtractedRow>,
    ) -> Result<FileExecutionOutcome, WalkError> {
        if let ProfileSink::Profiled(prof) = profile {
            prof.files_seen.0 += 1_usize;
        }
        if <&[u8]>::from(file.source).is_empty() {
            return Ok(FileExecutionOutcome {
                acceptance: SyntaxAcceptance::Rejected,
                hits: Vec::new(),
                diagnostics: Vec::new(),
            });
        }
        Ok(FileExecutionOutcome {
            acceptance: SyntaxAcceptance::Accepted,
            hits: vec![DirectHit {
                rule: RuleOrdinal(0_usize),
                id: NodeIdentity {
                    start: Offset::from(0_u32),
                    end: Offset::from(4_u32),
                    kind: KindBits::from(1_u16),
                },
                start: Offset::from(0_u32),
                end: Offset::from(4_u32),
            }],
            diagnostics: Vec::new(),
        })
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
