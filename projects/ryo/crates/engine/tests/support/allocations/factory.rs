//! Test composition helper for external engine allocation tests.

use instrumentation::Off;
use ryo_engine::execute::interface::ExecuteServicePort;
use ryo_language::author::types::ByteSlice;
use ryo_language::connection::errors::WalkError;
use ryo_language::{ByteSpan, NameText};
use ryo_operators::direct_match::concepts::compiler::interface::CompilerServicePort as _;
use ryo_operators::direct_match::interface::DirectMatchServicePort;
use ryo_operators::direct_match::schema::{DirectHit, DirectProgram, ExecutionProfile, FileContext};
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
}

/// Construct a zero-allocation engine for heap budget verification.
pub(crate) fn engine() -> impl ExecuteServicePort {
    let compiler = ryo_operators::direct_match::concepts::compiler::factory::new(Off);
    let program = match compiler.compile(&[], &[]) {
        Ok(program) => program,
        Err(err) => panic!("empty pack failed to compile: {err}"),
    };
    ryo_engine::factory::new(program, ZeroAllocMatcher, Off)
}
