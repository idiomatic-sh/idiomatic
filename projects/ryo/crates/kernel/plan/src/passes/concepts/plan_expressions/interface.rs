//! Inspect expression reads and push total predicates across joins.
use super::types::{ColumnTarget, MarkCount, Mention, PlanConjuncts, ReadAlias};
use crate::expansion::types::Steps;
use hashbrown::HashSet;
use ryo_operators::compare::types::PlanExpression;
use ryo_operators::operands::types::StepInputs;
use ryo_operators::operator_catalog::types::OperatorCall;
use ryo_operators::steps::types::StepNumber;
use ryo_tree::tree_read::types::Presence;
/// Inspect expression reads and push total predicates across joins.
pub trait PlanExpressionsServicePort: Send + Sync {
    /// Return the recorded input step ordinals referenced by `step` inside `steps`.
    fn step_inputs(&self, steps: &Steps, step: StepNumber) -> StepInputs;
    /// Collect the distinct aliases read by `expr`.
    fn aliases_read(&self, expr: &PlanExpression) -> HashSet<ReadAlias>;
    /// Flatten an `and` tree into its left-to-right conjuncts.
    fn conjuncts<'e>(&self, expr: &'e PlanExpression) -> PlanConjuncts<'e>;
    /// Whether any text argument of `step` equals `column`.
    fn mentions_column(&self, step: &OperatorCall, column: ColumnTarget<'_>) -> Mention;
    /// Push a total scalar predicate from a sole consumer select into an inner equijoin.
    fn mark_pushdowns(&self, steps: &mut Steps) -> MarkCount;
    /// Check a column read against the source aliases of one reader.
    fn reads_column(
        &self,
        expr: &PlanExpression,
        column: ColumnTarget<'_>,
        aliases: &[ReadAlias],
        unqualified: Presence,
    ) -> Mention;
}
