//! Test composition helper for external engine contract tests.

use instrumentation::Off;
use ryo_engine::execute::interface::ExecuteServicePort;
use ryo_language::author::types::ByteSlice;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_tree_provider::interface::{
    BindingRootSupport, BindingTargetSource, DirectiveSupport, EscapeIntroducers,
    MultiValuedFields, ProviderCapabilities, RawNameNormalization, StringDecodedSource,
    SyntaxPropertyMask,
};
use ryo_language::{KindBits, NameText, Offset, SyntaxAcceptance};
use ryo_operators::compare::schema::{ExtractProgram, ExtractedRow};
use ryo_operators::direct_match::concepts::compiler::interface::CompilerServicePort as _;
use ryo_operators::direct_match::interface::DirectMatchServicePort;
use ryo_operators::direct_match::schema::{
    DirectHit, DirectHitSink, DirectProgram, ExecutionOptions, ExecutionProfile, ExtractPlan,
    FileContext, FileExecutionOutcome, NodeIdentity, ProfileSink, RuleOrdinal, ScreenMode,
    StreamExecutionRequest,
};
use ryo_operators::direct_walk::schema::WalkAction;

/// Minimal direct-match double returning one deterministic hit per file.
struct SampleMatcher(DirectHit);

impl DirectMatchServicePort for SampleMatcher {
    type Scratch = ();

    fn new_scratch(&self) -> Self::Scratch {}

    fn enter_directory(
        &self,
        _program: &DirectProgram,
        _directory: NameText<'_>,
    ) -> Result<WalkAction, WalkError> {
        Ok(WalkAction::Descend)
    }

    fn execute(
        &self,
        _scratch: &mut Self::Scratch,
        _program: &DirectProgram,
        _file: FileContext<'_>,
        _source: ByteSlice<'_>,
        _mode: ScreenMode,
    ) -> Result<FileExecutionOutcome, WalkError> {
        Ok(FileExecutionOutcome {
            acceptance: SyntaxAcceptance::Accepted,
            hits: vec![self.0],
            diagnostics: Vec::new(),
        })
    }

    fn execute_profiled(
        &self,
        _scratch: &mut Self::Scratch,
        _program: &DirectProgram,
        _file: FileContext<'_>,
        _source: ByteSlice<'_>,
        profile: &mut ExecutionProfile,
    ) -> Result<FileExecutionOutcome, WalkError> {
        profile.files_seen.0 += 1;
        Ok(FileExecutionOutcome {
            acceptance: SyntaxAcceptance::Accepted,
            hits: vec![self.0],
            diagnostics: Vec::new(),
        })
    }

    fn extract_rows(
        &self,
        _scratch: &mut Self::Scratch,
        _program: &ExtractProgram,
        _file: FileContext<'_>,
        _source: ByteSlice<'_>,
        _out: &mut Vec<ExtractedRow>,
    ) -> Result<(), WalkError> {
        Ok(())
    }

    fn execute_and_extract(
        &self,
        _scratch: &mut Self::Scratch,
        _program: &DirectProgram,
        _extract: ExtractPlan<'_>,
        _file: FileContext<'_>,
        _source: ByteSlice<'_>,
        options: ExecutionOptions<'_>,
    ) -> Result<FileExecutionOutcome, WalkError> {
        if let ProfileSink::Profiled(prof) = options.profile {
            prof.files_seen.0 += 1;
        }
        Ok(FileExecutionOutcome {
            acceptance: SyntaxAcceptance::Accepted,
            hits: vec![self.0],
            diagnostics: Vec::new(),
        })
    }

    fn execute_and_extract_streaming<H>(
        &self,
        scratch: &mut Self::Scratch,
        request: StreamExecutionRequest<'_>,
        _hit_sink: &mut H,
    ) -> Result<FileExecutionOutcome, WalkError>
    where
        H: DirectHitSink,
    {
        self.execute_and_extract(
            scratch,
            request.program,
            request.extract,
            request.file,
            request.source,
            request.options,
        )
    }
}

/// Construct a deterministic engine that emits one hit per file.
pub(crate) fn engine()
-> Result<impl ExecuteServicePort, ryo_operators::direct_match::errors::DirectCompileError> {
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
