//! Pack expansion: initialization, rollback, rule recording, and emit building.
use crate::expansion::concepts::state::types::RollbackMark;
use crate::expansion::concepts::state::types::{PackExpander, ProgramScope};
use crate::expansion::interface::ExpandRequest;
use crate::expansion::types::ExpandedFailure;
use crate::expansion::types::RuleEmit;
use crate::expansion::types::{ExpandedRule, ExpandedUnplanned};
use crate::lower::errors::WrittenText;
use crate::lower::types::PackRule;
use crate::lower::types::RuleContext;
use ryo_relations::catalog::types::RelationLookup;
use ryo_ryoql::program::types::WrittenProgram;
/// Action after the first attempt to lower an observer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ObserverAction {
    /// Preserve the attempted rule outcome.
    Record,
    /// Discard tentative steps and retry when producers are visible.
    Retry,
}

/// Pack expansion: initialization, rollback, rule recording, and emit building.
pub trait PackServicePort: Send + Sync {
    /// Construct a fresh [`PackExpander`] for one expansion pass.
    fn begin_pack<'a>(
        &self,
        request: &ExpandRequest<'a>,
        file_inventory: RelationLookup,
    ) -> PackExpander<'a>;
    /// Record emit use for planned rules and preserve refusal identity otherwise.
    ///
    /// # Errors
    /// Returns a refusal when the rule was refused during expansion.
    fn record_rule(
        &self,
        expander: &mut PackExpander<'_>,
        rule: &PackRule,
        lowered: Result<RuleEmit, ExpandedFailure>,
    ) -> Result<ExpandedRule, ExpandedUnplanned>;
    /// Retry declared observations only while producer outputs are closed.
    fn defer_observer(
        &self,
        expander: &mut PackExpander<'_>,
        mark: &RollbackMark,
        context: &RuleContext,
        missing: &WrittenText,
    ) -> ObserverAction;
    /// Record a rule's declared observation outputs and resolve its final [`RuleEmit`].
    ///
    /// # Errors
    /// Returns a refusal when the output statement cannot be resolved.
    fn finish_written_program(
        &self,
        expander: &mut PackExpander<'_>,
        scope: &ProgramScope<'_>,
        rule: &PackRule,
        program: &WrittenProgram,
    ) -> Result<RuleEmit, ExpandedFailure>;
}
