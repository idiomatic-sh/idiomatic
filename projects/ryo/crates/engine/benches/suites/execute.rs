//! Replay workload exercising `ExecuteServicePort` over captured inputs.

use instrumentation::{Instruments, Off};
use ryo_engine::execute::interface::ExecuteServicePort;
use ryo_engine::execute::types::FileInput;
use ryo_language::author::types::ByteSlice;
use ryo_language::connection::errors::WalkError;
use ryo_language::{
    BindingRootSupport, BindingTargetSource, DirectiveSupport, EscapeIntroducers, KindBits,
    MultiValuedFields, NameText, Offset, ProviderCapabilities, RawNameNormalization,
    StringDecodedSource, SyntaxAcceptance, SyntaxPropertyMask,
};
use ryo_operators::compare::schema::{ExtractProgram, ExtractedRowList};
use ryo_operators::direct_match::concepts::compiler::interface::CompilerServicePort as _;
use ryo_operators::direct_match::interface::{
    DirectHitSinkServicePort, DirectMatchServicePort, DirectMatchStreamServicePort,
};
use ryo_operators::direct_match::schema::{
    DirectHit, DirectProgram, ExecutionProfile, FileContext, FileExecutionOutcome, NodeIdentity,
    RuleOrdinal,
};
use ryo_operators::direct_match::types::{
    DirectExtractPlan, DirectMatchStreamBind, ProfiledStreamExecutionRequest,
    StreamExecutionRequest,
};
use ryo_operators::direct_walk::schema::WalkAction;
use ryo_replay::{Capture, OperationId, OracleChecks, Preparation, ReplayCase, ReplayError};
use std::str;

/// Deterministic matcher double used by engine replay workloads.
pub(crate) struct ReplayMatcher {
    /// Fixed hit emitted for every non-empty file.
    hit: DirectHit,
}

/// Streaming session double for `ReplayMatcher`.
pub(crate) struct ReplayStreamSession<'a, H> {
    /// Borrowed matcher double.
    service: &'a mut ReplayMatcher,
    /// Borrowed hit sink.
    _sink: &'a mut H,
}

impl<'a, H> From<DirectMatchStreamBind<'a, ReplayMatcher, H>> for ReplayStreamSession<'a, H> {
    fn from(bind: DirectMatchStreamBind<'a, ReplayMatcher, H>) -> Self {
        Self {
            service: bind.service,
            _sink: bind.sink,
        }
    }
}

impl<H: DirectHitSinkServicePort> DirectMatchStreamServicePort for ReplayStreamSession<'_, H> {
    fn execute_and_extract_streaming(
        &mut self,
        request: StreamExecutionRequest<'_>,
    ) -> Result<FileExecutionOutcome, WalkError> {
        self.service.execute_and_extract(
            request.program,
            request.extract,
            request.file,
            request.source,
        )
    }

    fn execute_and_extract_diagnosed_streaming(
        &mut self,
        request: StreamExecutionRequest<'_>,
    ) -> Result<FileExecutionOutcome, WalkError> {
        self.service.execute_and_extract_diagnosed(
            request.program,
            request.extract,
            request.file,
            request.source,
        )
    }

    fn execute_and_extract_profiled_streaming(
        &mut self,
        request: ProfiledStreamExecutionRequest<'_>,
    ) -> Result<FileExecutionOutcome, WalkError> {
        self.service.execute_and_extract_profiled(
            request.program,
            request.extract,
            request.file,
            request.source,
            request.profile,
        )
    }

    fn execute_and_extract_diagnosed_profiled_streaming(
        &mut self,
        request: ProfiledStreamExecutionRequest<'_>,
    ) -> Result<FileExecutionOutcome, WalkError> {
        self.service.execute_and_extract_profiled(
            request.program,
            request.extract,
            request.file,
            request.source,
            request.profile,
        )
    }
}

/// Build an empty compiled program for engine replay composition.
pub(crate) fn empty_program() -> Result<DirectProgram, ReplayError> {
    let compiler = ryo_operators::direct_match::concepts::compiler::factory::new(Off);
    let caps = ProviderCapabilities {
        supported_properties: SyntaxPropertyMask::ALL,
        token_properties: SyntaxPropertyMask::ALL,
        static_name_raw_bytes: RawNameNormalization::Normalized,
        string_decoded_source: StringDecodedSource::LocalSpan,
        escape_introducers: EscapeIntroducers::Backslash,
        binding_target_source: BindingTargetSource::Verbatim,
        scoped_directives: DirectiveSupport::Unsupported,
        binding_root_axis: BindingRootSupport::Unsupported,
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
    type StreamSession<'a, H: DirectHitSinkServicePort + 'a>
        = ReplayStreamSession<'a, H>
    where
        Self: 'a + Sized;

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
    ) -> Result<FileExecutionOutcome, WalkError> {
        if <&[u8]>::from(source).is_empty() {
            return Ok(FileExecutionOutcome {
                acceptance: SyntaxAcceptance::Rejected,
                hits: Vec::new(),
                diagnostics: Vec::new(),
            });
        }
        Ok(FileExecutionOutcome {
            acceptance: SyntaxAcceptance::Accepted,
            hits: vec![self.hit],
            diagnostics: Vec::new(),
        })
    }

    fn execute_diagnosed(
        &mut self,
        program: &DirectProgram,
        file: FileContext<'_>,
        source: ByteSlice<'_>,
    ) -> Result<FileExecutionOutcome, WalkError> {
        self.execute(program, file, source)
    }

    fn execute_profiled(
        &mut self,
        program: &DirectProgram,
        file: FileContext<'_>,
        source: ByteSlice<'_>,
        profile: &mut ExecutionProfile,
    ) -> Result<FileExecutionOutcome, WalkError> {
        profile.files_seen.0 += 1;
        self.execute(program, file, source)
    }

    fn extract_rows(
        &mut self,
        _program: &ExtractProgram,
        _file: FileContext<'_>,
        source: ByteSlice<'_>,
        _out: &mut ExtractedRowList,
    ) -> Result<(), WalkError> {
        if <&[u8]>::from(source).is_empty() {
            return Err(WalkError::Rejected);
        }
        Ok(())
    }

    fn execute_and_extract(
        &mut self,
        _program: &DirectProgram,
        _extract: DirectExtractPlan<'_>,
        _file: FileContext<'_>,
        source: ByteSlice<'_>,
    ) -> Result<FileExecutionOutcome, WalkError> {
        if <&[u8]>::from(source).is_empty() {
            return Err(WalkError::Rejected);
        }
        Ok(FileExecutionOutcome {
            acceptance: SyntaxAcceptance::Accepted,
            hits: vec![self.hit],
            diagnostics: Vec::new(),
        })
    }

    fn execute_and_extract_diagnosed(
        &mut self,
        program: &DirectProgram,
        extract: DirectExtractPlan<'_>,
        file: FileContext<'_>,
        source: ByteSlice<'_>,
    ) -> Result<FileExecutionOutcome, WalkError> {
        self.execute_and_extract(program, extract, file, source)
    }

    fn execute_and_extract_profiled(
        &mut self,
        program: &DirectProgram,
        extract: DirectExtractPlan<'_>,
        file: FileContext<'_>,
        source: ByteSlice<'_>,
        profile: &mut ExecutionProfile,
    ) -> Result<FileExecutionOutcome, WalkError> {
        profile.files_seen.0 += 1;
        self.execute_and_extract(program, extract, file, source)
    }

    fn execute_and_extract_diagnosed_profiled(
        &mut self,
        program: &DirectProgram,
        extract: DirectExtractPlan<'_>,
        file: FileContext<'_>,
        source: ByteSlice<'_>,
        profile: &mut ExecutionProfile,
    ) -> Result<FileExecutionOutcome, WalkError> {
        self.execute_and_extract_profiled(program, extract, file, source, profile)
    }
}

/// Replay case covering `new_profile`, `execute_and_extract`, and `execute_and_extract_profiled`.
pub(crate) struct ExecuteReplay;

/// Prepared engine state for replay measurement.
pub(crate) struct PreparedExecute<W: ExecuteServicePort> {
    /// Engine service under replay.
    worker: W,
    /// Captured sample source bytes.
    source: Vec<u8>,
    /// Profile buffer reused by `execute_and_extract_profiled`.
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
        let source = capture.file("sample.txt")?.to_vec();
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
                source,
                profile,
            },
            expected,
        })
    }

    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        let sample = FileInput {
            path: NameText::from("sample.txt"),
            source: ByteSlice::from(state.source.as_slice()),
        };
        let quiet = state
            .worker
            .execute_and_extract(DirectExtractPlan::None, sample);
        let profiled = state.worker.execute_and_extract_profiled(
            DirectExtractPlan::None,
            sample,
            &mut state.profile,
        );
        match (quiet, profiled) {
            (Ok(first), Ok(second)) if first.hits == second.hits => first.hits.len(),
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
