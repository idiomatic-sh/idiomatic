//! Split operations for the selected lowering graph.
use crate::expansion::types::RuleEmit;
use crate::expansion::types::Steps;
use crate::lower::types::SplitRuleSteps;
use ryo_operators::prepare::types::RuleOrdinal;
use ryo_operators::run::types::StepCount;
use ryo_operators::steps::types::StepNumber;

/// Extract the reachable step subset for one emitting rule, renumbered densely from 0.
pub trait SplitServicePort {
    /// Count distinct steps reachable from `root`.
    fn count_reachable_steps(&self, steps: &Steps, root: StepNumber) -> StepCount;
    /// A rewrite can leave a single-rule plan with unconsumed intermediate steps.
    /// In a DAG every disconnected branch ends at a sink other than the rule's emit.
    /// Check after kind validation so even an unused invalid kind still refuses the rule.
    fn compact_disconnected(&self, steps: &mut Steps, ordinal: RuleOrdinal, emit: &mut RuleEmit);
    /// Extract the reachable step subset for one emitting rule, renumbered densely from 0.
    fn split_rule_steps(
        &self,
        pack_steps: &Steps,
        ordinal: RuleOrdinal,
        rule_emit: &RuleEmit,
    ) -> SplitRuleSteps;
}
