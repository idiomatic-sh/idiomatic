//! Test fixtures for batch structural query execution.

use super::types::{
    BatchBytes, BatchPath, FileFindings, FileIndex, ProfileRecording, QueryReport, QueryRequest,
    RecordedProfile, SourceFile,
};
use instrumentation::Off;
use ryo_engine::execute::interface::ExecuteServicePort;
use ryo_engine::execute::types::{FileHits, FileInput};
use ryo_language::connection::errors::WalkError;
use ryo_language::{KindBits, Offset};
use ryo_operators::direct_match::concepts::compiler::interface::CompilerServicePort as _;
use ryo_operators::direct_match::schema::{
    DirectHit, ExecutionProfile, NodeIdentity, RuleOrdinal,
};

pub(crate) mod contract;

/// Deterministic execution engine double returning one hit per non-empty file.
pub(crate) struct StubEngine {
    /// Sample hit emitted for non-empty source files.
    hit: DirectHit,
}

/// Execution engine double that always fails with `WalkError::Library`.
pub(crate) struct FailingEngine;

impl ExecuteServicePort for StubEngine {
    fn new_profile(&self) -> ExecutionProfile {
        let compiler = ryo_operators::direct_match::concepts::compiler::factory::new(Off);
        let program = match compiler.compile(&[], &[]) {
            Ok(program) => program,
            Err(err) => panic!("empty pack failed to compile: {err}"),
        };
        ExecutionProfile::from(&program)
    }

    fn execute(&mut self, file: FileInput<'_>) -> Result<FileHits, WalkError> {
        if <&[u8]>::from(file.source).is_empty() {
            return Err(WalkError::Rejected);
        }
        Ok(FileHits {
            hits: vec![self.hit],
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

impl ExecuteServicePort for FailingEngine {
    fn new_profile(&self) -> ExecutionProfile {
        let compiler = ryo_operators::direct_match::concepts::compiler::factory::new(Off);
        let program = match compiler.compile(&[], &[]) {
            Ok(program) => program,
            Err(err) => panic!("empty pack failed to compile: {err}"),
        };
        ExecutionProfile::from(&program)
    }

    fn execute(&mut self, _file: FileInput<'_>) -> Result<FileHits, WalkError> {
        Err(WalkError::Library)
    }

    fn execute_profiled(
        &mut self,
        _file: FileInput<'_>,
        _profile: &mut ExecutionProfile,
    ) -> Result<FileHits, WalkError> {
        Err(WalkError::Library)
    }
}

/// Deterministic hit emitted by `StubEngine`.
pub(crate) fn sample_hit() -> DirectHit {
    DirectHit {
        rule: RuleOrdinal(0),
        id: NodeIdentity {
            start: Offset::from(0_u32),
            end: Offset::from(4_u32),
            kind: KindBits::from(1_u16),
        },
        start: Offset::from(0_u32),
        end: Offset::from(4_u32),
    }
}

/// Build the deterministic stub execution engine.
pub(crate) fn stub_engine() -> StubEngine {
    StubEngine { hit: sample_hit() }
}

/// Build a valid quiet batch request with one matching file and one rejected empty file.
pub(crate) fn quiet_request() -> QueryRequest {
    QueryRequest {
        files: vec![
            SourceFile {
                path: BatchPath(String::from("a.txt")),
                source: BatchBytes(b"body".to_vec()),
            },
            SourceFile {
                path: BatchPath(String::from("empty.txt")),
                source: BatchBytes(Vec::new()),
            },
        ],
        recording: ProfileRecording::Off,
    }
}

/// Build an empty batch request that must be refused.
pub(crate) fn empty_request() -> QueryRequest {
    QueryRequest {
        files: Vec::new(),
        recording: ProfileRecording::Off,
    }
}

/// Independent expected report for `quiet_request()`.
pub(crate) fn expected_quiet_report() -> QueryReport {
    QueryReport {
        files: vec![FileFindings {
            file_index: FileIndex(0),
            hits: vec![sample_hit()],
        }],
        profile: RecordedProfile::Off,
    }
}
