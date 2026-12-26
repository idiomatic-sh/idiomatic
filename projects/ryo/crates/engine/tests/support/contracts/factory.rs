//! Test composition helper for external engine contract tests.

use instrumentation::Off;
use ryo_engine::execute::interface::ExecuteServicePort;
use ryo_language::author::types::ByteSlice;
use ryo_language::connection::errors::WalkError;
use ryo_language::{ByteSpan, KindBits, NameText, Offset};
use ryo_operators::direct_match::concepts::compiler::interface::CompilerServicePort as _;
use ryo_operators::direct_match::interface::DirectMatchServicePort;
use ryo_operators::direct_match::schema::{
    DirectHit, DirectProgram, ExecutionProfile, FileContext, NodeIdentity, RuleOrdinal,
};
use ryo_operators::direct_walk::schema::WalkAction;

/// Minimal direct-match double returning one deterministic hit per file.
struct SampleMatcher(DirectHit);

impl DirectMatchServicePort for SampleMatcher {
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
        Ok(vec![self.0])
    }

    fn execute_profiled(
        &mut self,
        _program: &DirectProgram,
        _file: FileContext<'_>,
        _source: ByteSlice<'_>,
        profile: &mut ExecutionProfile,
    ) -> Result<Vec<DirectHit>, WalkError> {
        profile.files_seen.0 += 1;
        Ok(vec![self.0])
    }

    fn execute_diagnosed(
        &mut self,
        _program: &DirectProgram,
        _file: FileContext<'_>,
        _source: ByteSlice<'_>,
        _diagnostics: &mut Vec<ByteSpan>,
    ) -> Result<Vec<DirectHit>, WalkError> {
        Ok(vec![self.0])
    }
}

/// Construct a deterministic engine that emits one hit per file.
pub(crate) fn engine() -> impl ExecuteServicePort {
    let compiler = ryo_operators::direct_match::concepts::compiler::factory::new(Off);
    let program = match compiler.compile(&[], &[]) {
        Ok(program) => program,
        Err(err) => panic!("empty pack failed to compile: {err}"),
    };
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
    ryo_engine::factory::new(program, SampleMatcher(hit), Off)
}
