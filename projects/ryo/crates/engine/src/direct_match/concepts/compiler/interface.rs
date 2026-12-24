//! Contract for compiling `MatchPlan` packs into a stateless `DirectProgram`.

use crate::direct_match::schema::{DirectCompileError, DirectProgram};
use ryo_language::GrammarClosure;
use ryo_plan::pattern_plan::types::MatchPlan;

/// Compile structural plans into flat O(1) kind dispatch, path gates, and literal screens.
pub(crate) trait CompilerServicePort: Send + Sync {
    /// Lower `plans` and `grammar` once before traversing files.
    ///
    /// # Errors
    /// Rejects invalid regexes or conflicting comment directive grammars.
    fn compile(
        &self,
        grammar: &[GrammarClosure],
        plans: &[MatchPlan],
    ) -> Result<DirectProgram, DirectCompileError>;
}
