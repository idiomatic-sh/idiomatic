//! Structural pack compilation.
use super::schema::{AnchorProgram, ScheduleError};
use ryo_language::GrammarClosure;
use ryo_plan::pattern_plan::types::MatchPlan;
/// Lower an ordered pack once before walking files.
pub trait PackCompileServicePort: Send + Sync {
    /// Group structurally identical continuations and index their discriminants.
    ///
    /// # Errors
    ///
    /// Refuses dependencies whose operands are unavailable at evaluation time.
    fn compile(
        &self,
        grammar: &[GrammarClosure],
        plans: &[MatchPlan],
    ) -> Result<AnchorProgram, ScheduleError>;
}
