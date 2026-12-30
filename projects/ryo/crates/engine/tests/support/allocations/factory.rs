//! Test composition helper for external engine allocation tests.

use instrumentation::Off;
use ryo_engine::execute::interface::ExecuteServicePort;
use ryo_engine::execute::types::FileInput;
use ryo_language::author::types::ByteSlice;
use ryo_language::connection::errors::WalkError;
use ryo_language::{
    BindingRootSupport, BindingTargetSource, DirectiveSupport, EscapeIntroducers,
    MultiValuedFields, NameText, ProviderCapabilities, RawNameNormalization, StringDecodedSource,
    SyntaxAcceptance, SyntaxPropertyMask,
};
use ryo_operators::compare::schema::{ExtractProgram, ExtractedRowList};
use ryo_operators::direct_match::concepts::compiler::interface::CompilerServicePort as _;
use ryo_operators::direct_match::interface::{
    DirectHitSinkServicePort, DirectMatchServicePort, DirectMatchStreamServicePort,
};
use ryo_operators::direct_match::schema::{
    DirectProgram, ExecutionProfile, FileContext, FileExecutionOutcome,
};
use ryo_operators::direct_match::types::{
    DirectExtractPlan, DirectMatchStreamBind, ProfiledStreamExecutionRequest,
    StreamExecutionRequest,
};
use ryo_operators::direct_walk::schema::WalkAction;

/// Zero-allocation direct-match double for measuring wrapper overhead.
struct ZeroAllocMatcher;

/// Streaming session double for `ZeroAllocMatcher`.
struct ZeroAllocStreamSession<'a, H> {
    /// Borrowed matcher double.
    service: &'a mut ZeroAllocMatcher,
    /// Borrowed hit sink.
    _sink: &'a mut H,
}

impl<'a, H> From<DirectMatchStreamBind<'a, ZeroAllocMatcher, H>> for ZeroAllocStreamSession<'a, H> {
    fn from(bind: DirectMatchStreamBind<'a, ZeroAllocMatcher, H>) -> Self {
        Self {
            service: bind.service,
            _sink: bind.sink,
        }
    }
}

impl<H: DirectHitSinkServicePort> DirectMatchStreamServicePort for ZeroAllocStreamSession<'_, H> {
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

impl DirectMatchServicePort for ZeroAllocMatcher {
    type StreamSession<'a, H: DirectHitSinkServicePort + 'a>
        = ZeroAllocStreamSession<'a, H>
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
            hits: Vec::new(),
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

/// Construct a zero-allocation engine for heap budget verification.
pub(crate) fn engine() -> impl ExecuteServicePort {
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
    let program = match compiler.compile_with_capabilities(&[], caps, &[]) {
        Ok(program) => program,
        Err(err) => panic!("empty pack failed to compile: {err}"),
    };
    ryo_engine::factory::new(program, ZeroAllocMatcher, Off)
}

/// Run one quiet single-session execution without adding heap allocations.
pub(crate) fn run_quiet<E: ExecuteServicePort>(
    engine: &mut E,
    input: FileInput<'_>,
) -> Result<FileExecutionOutcome, WalkError> {
    engine.execute_and_extract(DirectExtractPlan::None, input)
}
