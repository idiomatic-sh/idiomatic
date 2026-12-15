//! Scope helpers, view extractors, and hash-consed step appending for pack expansion.
use crate::expansion::concepts::state::types::ProgramScope;
use crate::expansion::types::ExpandedFailure;
use crate::lower::types::PackRule;
use ryo_ryoql::WrittenProgram;

/// Scope helpers, view extractors, and hash-consed step appending for pack expansion.
pub(crate) trait StateServicePort: Send + Sync {
    /// Bind a rule's imports and declared parameter values into a fresh [`ProgramScope`].
    fn prepare_rule_scope<'p>(
        &self,
        rule: &PackRule,
        program: &'p WrittenProgram,
    ) -> Result<ProgramScope<'p>, ExpandedFailure>;
}
