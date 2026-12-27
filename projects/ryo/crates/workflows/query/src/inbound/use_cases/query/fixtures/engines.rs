//! Deterministic stub execution engines and request fixtures for batch query tests.

use super::super::types::{
    BatchBytes, BatchExecutionStats, BatchPath, DiagnosticStage, FileDiagnostic, FileFindings,
    FileIndex, ProfileRecording, QueryReport, QueryRequest, RecordedProfile, RejectedFile,
    SourceFile,
};
use instrumentation::Off;
use ryo_engine::execute::interface::ExecuteServicePort;
use ryo_engine::execute::types::{FileHits, FileInput};
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_tree_provider::interface::{
    MultiValuedFields, ProviderCapabilities, RawNameNormalization, StringDecodedSource,
    SyntaxPropertyMask,
};
use ryo_language::{ByteSpan, KindBits, Offset, SyntaxAcceptance};
use ryo_operators::compare::schema::{ExtractProgram, ExtractedRow};
use ryo_operators::direct_match::concepts::compiler::interface::CompilerServicePort as _;
use ryo_operators::direct_match::schema::{
    DirectHit, ExecutionProfile, ExtractPlan, FileExecutionOutcome, NodeIdentity, ProfileSink,
    RuleOrdinal,
};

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
        let caps = ProviderCapabilities {
            supported_properties: SyntaxPropertyMask::ALL,
            token_properties: SyntaxPropertyMask::ALL,
            static_name_raw_bytes: RawNameNormalization::Normalized,
            string_decoded_source: StringDecodedSource::LocalSpan,
            multi_valued_fields: MultiValuedFields::EMPTY,
        };
        let program = match compiler.compile_with_capabilities(&[], caps, &[]) {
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
                diagnostics: vec![ByteSpan {
                    start: Offset::from(0_u32),
                    end: Offset::from(0_u32),
                }],
            });
        }
        Ok(FileExecutionOutcome {
            acceptance: SyntaxAcceptance::Accepted,
            hits: vec![self.hit],
            diagnostics: Vec::new(),
        })
    }
}

impl ExecuteServicePort for FailingEngine {
    fn new_profile(&self) -> ExecutionProfile {
        let compiler = ryo_operators::direct_match::concepts::compiler::factory::new(Off);
        let caps = ProviderCapabilities {
            supported_properties: SyntaxPropertyMask::ALL,
            token_properties: SyntaxPropertyMask::ALL,
            static_name_raw_bytes: RawNameNormalization::Normalized,
            string_decoded_source: StringDecodedSource::LocalSpan,
            multi_valued_fields: MultiValuedFields::EMPTY,
        };
        let program = match compiler.compile_with_capabilities(&[], caps, &[]) {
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

    fn extract_rows(
        &mut self,
        _extract: &ExtractProgram,
        _file: FileInput<'_>,
        _out: &mut Vec<ExtractedRow>,
    ) -> Result<(), WalkError> {
        Err(WalkError::Library)
    }

    fn execute_and_extract(
        &mut self,
        _extract: ExtractPlan<'_>,
        _file: FileInput<'_>,
        _profile: ProfileSink<'_>,
        _rows_out: &mut Vec<ExtractedRow>,
    ) -> Result<FileExecutionOutcome, WalkError> {
        Err(WalkError::Library)
    }
}

/// Deterministic hit emitted by `StubEngine`.
pub(crate) fn sample_hit() -> DirectHit {
    DirectHit {
        rule: RuleOrdinal(0_usize),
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
    let diag = ByteSpan {
        start: Offset::from(0_u32),
        end: Offset::from(0_u32),
    };
    QueryReport {
        files: vec![FileFindings {
            file_index: FileIndex(0_usize),
            hits: vec![sample_hit()],
        }],
        rejected_files: vec![RejectedFile {
            file_index: FileIndex(1_usize),
            path: BatchPath(String::from("empty.txt")),
            diagnostics: vec![diag],
        }],
        diagnostics: vec![FileDiagnostic {
            file_index: FileIndex(1_usize),
            path: BatchPath(String::from("empty.txt")),
            stage: DiagnosticStage::StageOne,
            spans: vec![diag],
        }],
        stats: BatchExecutionStats {
            files_executed: 2_usize,
            files_from_cache: 0_usize,
            files_rejected: 1_usize,
        },
        profile: RecordedProfile::Off,
    }
}
