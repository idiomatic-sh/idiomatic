//! Replay workload exercising `ExecuteServicePort` over captured inputs.

use instrumentation::{Instruments, Off};
use ryo_engine::execute::interface::ExecuteServicePort;
use ryo_engine::execute::types::{FileHits, FileInput};
use ryo_language::author::types::ByteSlice;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_tree_provider::interface::{
    MultiValuedFields, ProviderCapabilities, RawNameNormalization, StringDecodedSource,
    SyntaxPropertyMask,
};
use ryo_language::{ByteSpan, KindBits, NameText, Offset, SyntaxAcceptance};
use ryo_operators::compare::schema::{ExtractProgram, ExtractedRow};
use ryo_operators::direct_match::concepts::compiler::interface::CompilerServicePort as _;
use ryo_operators::direct_match::interface::DirectMatchServicePort;
use ryo_operators::direct_match::schema::{
    DirectHit, DirectProgram, ExecutionProfile, ExtractPlan, FileContext, FileExecutionOutcome,
    NodeIdentity, ProfileSink, RuleOrdinal,
};
use ryo_operators::direct_walk::schema::WalkAction;
use ryo_replay::{Capture, OperationId, OracleChecks, Preparation, ReplayCase, ReplayError};
use std::str;

/// Deterministic matcher double used by engine replay workloads.
pub(crate) struct ReplayMatcher {
    /// Fixed hit emitted for every non-empty file.
    hit: DirectHit,
}

/// Build an empty compiled program for engine replay composition.
pub(crate) fn empty_program() -> Result<DirectProgram, ReplayError> {
    let compiler = ryo_operators::direct_match::concepts::compiler::factory::new(Off);
    let caps = ProviderCapabilities {
        supported_properties: SyntaxPropertyMask::ALL,
        token_properties: SyntaxPropertyMask::ALL,
        static_name_raw_bytes: RawNameNormalization::Normalized,
        string_decoded_source: StringDecodedSource::LocalSpan,
        multi_valued_fields: MultiValuedFields::EMPTY,
    };
    compiler
        .compile_with_capabilities(&[], caps, &[])
        .map_err(|err| ReplayError::new(format!("empty pack failed to compile: {err}")))
}

/// Construct the deterministic replay matcher.
pub(crate) fn stub_matcher() -> ReplayMatcher {
    ReplayMatcher {
        hit: DirectHit {
            rule: RuleOrdinal(0),
            id: NodeIdentity {
                start: Offset::from(0_u32),
                end: Offset::from(4_u32),
                kind: KindBits::from(1_u16),
            },
            start: Offset::from(0_u32),
            end: Offset::from(4_u32),
        },
    }
}

impl DirectMatchServicePort for ReplayMatcher {
    fn enter_directory(
        &self,
        _program: &DirectProgram,
        _directory: NameText<'_>,
    ) -> Result<WalkAction, WalkError> {
        Ok(WalkAction::Descend)
    }

    fn execute(
        &mut self,
        _program: &DirectProgram,
        _file: FileContext<'_>,
        source: ByteSlice<'_>,
    ) -> Result<Vec<DirectHit>, WalkError> {
        if <&[u8]>::from(source).is_empty() {
            return Err(WalkError::Rejected);
        }
        Ok(vec![self.hit])
    }

    fn execute_profiled(
        &mut self,
        _program: &DirectProgram,
        _file: FileContext<'_>,
        source: ByteSlice<'_>,
        profile: &mut ExecutionProfile,
    ) -> Result<Vec<DirectHit>, WalkError> {
        profile.files_seen.0 += 1;
        if <&[u8]>::from(source).is_empty() {
            return Err(WalkError::Rejected);
        }
        Ok(vec![self.hit])
    }

    fn execute_diagnosed(
        &mut self,
        _program: &DirectProgram,
        _file: FileContext<'_>,
        source: ByteSlice<'_>,
        _diagnostics: &mut Vec<ByteSpan>,
    ) -> Result<Vec<DirectHit>, WalkError> {
        if <&[u8]>::from(source).is_empty() {
            return Err(WalkError::Rejected);
        }
        Ok(vec![self.hit])
    }

    fn extract_rows(
        &mut self,
        _program: &ExtractProgram,
        _file: FileContext<'_>,
        source: ByteSlice<'_>,
        _out: &mut Vec<ExtractedRow>,
    ) -> Result<(), WalkError> {
        if <&[u8]>::from(source).is_empty() {
            return Err(WalkError::Rejected);
        }
        Ok(())
    }

    fn execute_and_extract(
        &mut self,
        _program: &DirectProgram,
        _extract: ExtractPlan<'_>,
        _file: FileContext<'_>,
        source: ByteSlice<'_>,
        profile: ProfileSink<'_>,
        _rows_out: &mut Vec<ExtractedRow>,
    ) -> Result<FileExecutionOutcome, WalkError> {
        if let ProfileSink::Profiled(prof) = profile {
            prof.files_seen.0 += 1;
        }
        if <&[u8]>::from(source).is_empty() {
            return Err(WalkError::Rejected);
        }
        Ok(FileExecutionOutcome {
            acceptance: SyntaxAcceptance::Accepted,
            hits: vec![self.hit],
            diagnostics: Vec::new(),
        })
    }
}

/// Replay case covering `new_profile`, `execute`, and `execute_profiled`.
pub(crate) struct ExecuteReplay;

/// Prepared engine state for replay measurement.
pub(crate) struct PreparedExecute<W> {
    /// Engine service under replay.
    worker: W,
    /// Profile buffer reused by `execute_profiled`.
    profile: ExecutionProfile,
}

impl<I: Instruments, W: ExecuteServicePort + 'static> ReplayCase<I, W> for ExecuteReplay {
    const OPERATION: OperationId = OperationId::new("engine.execute");
    type Prepared = PreparedExecute<W>;
    type Expected = usize;
    type Output<'a> = usize;

    fn prepare(
        capture: &Capture,
        kit: W,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let expected_bytes = capture.file("answer.txt")?;
        let expected_text = str::from_utf8(expected_bytes)
            .map_err(|err| ReplayError::new(format!("non-UTF-8 expected count: {err}")))?;
        let expected: usize = expected_text
            .trim()
            .parse()
            .map_err(|err| ReplayError::new(format!("invalid expected count: {err}")))?;
        let profile = kit.new_profile();
        Ok(Preparation {
            prepared: PreparedExecute {
                worker: kit,
                profile,
            },
            expected,
        })
    }

    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        let sample = FileInput {
            path: NameText::from("sample.txt"),
            source: ByteSlice::from(b"body".as_slice()),
        };
        let quiet = state.worker.execute(sample);
        let profiled = state.worker.execute_profiled(sample, &mut state.profile);
        match (quiet, profiled) {
            (Ok(FileHits { hits: first }), Ok(FileHits { hits: second })) if first == second => {
                first.len()
            }
            _ => 0,
        }
    }

    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        checks.check(
            "hits",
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
