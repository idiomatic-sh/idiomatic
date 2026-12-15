//! Pack expansion: initialization, rollback, rule recording, and emit building.
use crate::expansion::concepts::state::types::{PackExpander, ProgramScope};
use crate::expansion::types::ExpandedFailure;
use crate::lower::types::{PackRule, RuleEmit};
use ryo_ryoql::WrittenProgram;

/// Pack expansion: initialization, rollback, rule recording, and emit building.
pub(crate) trait PackServicePort: Send + Sync {
    /// Record a rule's declared observation outputs and resolve its final [`RuleEmit`].
    fn finish_written_program(
        &self,
        expander: &mut PackExpander<'_>,
        scope: &ProgramScope<'_>,
        rule: &PackRule,
        program: &WrittenProgram,
    ) -> Result<RuleEmit, ExpandedFailure>;
}
