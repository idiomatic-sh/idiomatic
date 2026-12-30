//! Test composition helper for external engine contract tests.

use instrumentation::Off;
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
use ryo_operators::direct_match::errors::DirectCompileError;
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

/// Minimal direct-match double returning one deterministic hit per file.
struct SampleMatcher(DirectHit);

/// Streaming session double for `SampleMatcher`.
struct SampleStreamSession<'a, H> {
    /// Borrowed matcher double.
    service: &'a mut SampleMatcher,
    /// Borrowed hit sink.
    _sink: &'a mut H,
}

impl<'a, H> From<DirectMatchStreamBind<'a, SampleMatcher, H>> for SampleStreamSession<'a, H> {
    fn from(bind: DirectMatchStreamBind<'a, SampleMatcher, H>) -> Self {
        Self {
            service: bind.service,
            _sink: bind.sink,
        }
    }
}

impl<H: DirectHitSinkServicePort> DirectMatchStreamServicePort for SampleStreamSession<'_, H> {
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

impl DirectMatchServicePort for SampleMatcher {
    type StreamSession<'a, H: DirectHitSinkServicePort + 'a>
        = SampleStreamSession<'a, H>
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
        _source: ByteSlice<'_>,
    ) -> Result<FileExecutionOutcome, WalkError> {
        Ok(FileExecutionOutcome {
            acceptance: SyntaxAcceptance::Accepted,
            hits: vec![self.0],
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
        _source: ByteSlice<'_>,
        _out: &mut ExtractedRowList,
    ) -> Result<(), WalkError> {
        Ok(())
    }

    fn execute_and_extract(
        &mut self,
        program: &DirectProgram,
        _extract: DirectExtractPlan<'_>,
        file: FileContext<'_>,
        source: ByteSlice<'_>,
    ) -> Result<FileExecutionOutcome, WalkError> {
        self.execute(program, file, source)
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
        _extract: DirectExtractPlan<'_>,
        file: FileContext<'_>,
        source: ByteSlice<'_>,
        profile: &mut ExecutionProfile,
    ) -> Result<FileExecutionOutcome, WalkError> {
        self.execute_profiled(program, file, source, profile)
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

/// Construct a deterministic engine that emits one hit per file.
pub(crate) fn engine() -> Result<impl ExecuteServicePort, DirectCompileError> {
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
    let program = compiler.compile_with_capabilities(&[], caps, &[])?;
    let hit = DirectHit {
        rule: RuleOrdinal(0),
        id: NodeIdentity {
            start: Offset::from(0_u32),
            end: Offset::from(3_u32),
            kind: KindBits::from(2_u16),
        },
        start: Offset::from(0_u32),
        end: Offset::from(3_u32),
    };
    Ok(ryo_engine::factory::new(program, SampleMatcher(hit), Off))
}

/// Run a quiet single-session execution through `engine`.
pub(crate) fn run_quiet<E: ExecuteServicePort>(
    engine: &mut E,
    input: FileInput<'_>,
) -> Result<FileExecutionOutcome, WalkError> {
    engine.execute_and_extract(DirectExtractPlan::None, input)
}

/// Run a profiled single-session execution through `engine`.
pub(crate) fn run_profiled<E: ExecuteServicePort>(
    engine: &mut E,
    input: FileInput<'_>,
    profile: &mut ExecutionProfile,
) -> Result<FileExecutionOutcome, WalkError> {
    engine.execute_and_extract_profiled(DirectExtractPlan::None, input, profile)
}
