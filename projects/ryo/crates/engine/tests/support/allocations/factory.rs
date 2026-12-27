//! Test composition helper for external engine allocation tests.

use instrumentation::Off;
use ryo_engine::execute::interface::ExecuteServicePort;
use ryo_language::author::types::ByteSlice;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_tree_provider::interface::{
    MultiValuedFields, ProviderCapabilities, RawNameNormalization, StringDecodedSource,
    SyntaxPropertyMask,
};
use ryo_language::{ByteSpan, NameText, SyntaxAcceptance};
use ryo_operators::compare::schema::{ExtractProgram, ExtractedRow};
use ryo_operators::direct_match::concepts::compiler::interface::CompilerServicePort as _;
use ryo_operators::direct_match::interface::DirectMatchServicePort;
use ryo_operators::direct_match::schema::{
    DirectHit, DirectProgram, ExecutionProfile, ExtractPlan, FileContext, FileExecutionOutcome,
    ProfileSink,
};
use ryo_operators::direct_walk::schema::WalkAction;

/// Zero-allocation direct-match double for measuring wrapper overhead.
struct ZeroAllocMatcher;

impl DirectMatchServicePort for ZeroAllocMatcher {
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
    ) -> Result<Vec<DirectHit>, WalkError> {
        Ok(Vec::new())
    }

    fn execute_profiled(
        &mut self,
        _program: &DirectProgram,
        _file: FileContext<'_>,
        _source: ByteSlice<'_>,
        profile: &mut ExecutionProfile,
    ) -> Result<Vec<DirectHit>, WalkError> {
        profile.files_seen.0 += 1;
        Ok(Vec::new())
    }

    fn execute_diagnosed(
        &mut self,
        _program: &DirectProgram,
        _file: FileContext<'_>,
        _source: ByteSlice<'_>,
        _diagnostics: &mut Vec<ByteSpan>,
    ) -> Result<Vec<DirectHit>, WalkError> {
        Ok(Vec::new())
    }

    fn extract_rows(
        &mut self,
        _program: &ExtractProgram,
        _file: FileContext<'_>,
        _source: ByteSlice<'_>,
        _out: &mut Vec<ExtractedRow>,
    ) -> Result<(), WalkError> {
        Ok(())
    }

    fn execute_and_extract(
        &mut self,
        _program: &DirectProgram,
        _extract: ExtractPlan<'_>,
        _file: FileContext<'_>,
        _source: ByteSlice<'_>,
        profile: ProfileSink<'_>,
        _rows_out: &mut Vec<ExtractedRow>,
    ) -> Result<FileExecutionOutcome, WalkError> {
        if let ProfileSink::Profiled(prof) = profile {
            prof.files_seen.0 += 1;
        }
        Ok(FileExecutionOutcome {
            acceptance: SyntaxAcceptance::Accepted,
            hits: Vec::new(),
            diagnostics: Vec::new(),
        })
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
        multi_valued_fields: MultiValuedFields::EMPTY,
    };
    let program = match compiler.compile_with_capabilities(&[], caps, &[]) {
        Ok(program) => program,
        Err(err) => panic!("empty pack failed to compile: {err}"),
    };
    ryo_engine::factory::new(program, ZeroAllocMatcher, Off)
}
