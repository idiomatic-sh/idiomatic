//! Compile the operations attached to a single structural terminal.
use crate::pack_compile::schema::{AnchorProgram, ScheduleError};
use ryo_plan::pattern_plan::types::MatchClause;

/// Output rule ordinal.
type RuleIndex = usize;
/// Schedule projections against the selected provider.
pub trait FlowCompileServicePort: Send + Sync {
    /// Index the admitted roots and child reductions after all flows are known.
    /// # Errors
    /// Reject malformed dependencies.
    fn schedule(&self, program: &mut AnchorProgram) -> Result<(), ScheduleError>;
    /// Append one flow in terminal order.
    ///
    /// # Errors
    ///
    /// Reject unavailable properties or invalid guard and directive expressions.
    fn compile_flow(
        &self,
        program: &mut AnchorProgram,
        rule: RuleIndex,
        plan: &MatchClause,
    ) -> Result<(), ScheduleError>;
}
