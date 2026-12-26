//! Pack compiler contract lowering `&[MatchPlan]` into a `DirectProgram`.

use crate::direct_match::errors::DirectCompileError;
use crate::direct_match::schema::DirectProgram;
use ryo_language::GrammarClosure;
use ryo_plan::pattern_plan::types::MatchPlan;

/// Compile a declarative rule pack once into a stateless direct-pull program.
pub trait CompilerServicePort: Send + Sync {
    /// Lower every `MatchPlan` against `grammar` into a pre-screened `DirectProgram`.
    ///
    /// # Errors
    /// Rejects malformed regexes, conflicting comment grammars, or invalid keyed edges.
    fn compile(
        &self,
        grammar: &[GrammarClosure],
        plans: &[MatchPlan],
    ) -> Result<DirectProgram, DirectCompileError>;
}
