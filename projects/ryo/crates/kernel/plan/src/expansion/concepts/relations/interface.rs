//! Relation lowering: context table calls, declared/bound descriptions, and interning.
use crate::expansion::concepts::state::types::{
    PackExpander, ProducerSteps, RelationKeyRef, ResolvedRelation,
};
use crate::expansion::concepts::state::types::{StepBinding, UnboundStepKind};
use crate::expansion::types::ExpandedFailure;
use crate::lower::types::ContextObservation;
use crate::lower::types::ContextTable;
use crate::lower::types::RuleContext;
use ryo_operators::operator_catalog::types::OperatorCall;
use ryo_operators::steps::types::StepNumber;
use ryo_relations::catalog::types::RelationLookup;
use ryo_table::table::types::ColumnName;

/// Relation lowering: context table calls, declared/bound descriptions, and interning.
pub trait RelationsServicePort: Send + Sync {
    /// Classify a step binding missing from local scope against bound and rule observations.
    fn classify_unbound_step<'a>(
        &self,
        expander: &PackExpander<'_>,
        context: &'a RuleContext,
        name: StepBinding<'_>,
    ) -> UnboundStepKind<'a>;
    /// Collect recorded producer output steps for an observation.
    fn observation_producer_steps(
        &self,
        expander: &PackExpander<'_>,
        seen: &ContextObservation,
    ) -> ProducerSteps;
    /// Build the constant [`OperatorCall::Rows`] step for a [`ContextTable`].
    fn context_table_call(&self, table: &ContextTable) -> OperatorCall;
    /// Build the projection `Select` keeping an observation's declared columns from one producer output.
    fn producer_select(&self, output: StepNumber, columns: &[ColumnName]) -> OperatorCall;
    /// Return the catalog's file inventory if available.
    fn file_inventory(&self) -> RelationLookup;
    /// Resolve a relation name against catalog, declared, hosted, or bound observations.
    ///
    /// # Errors
    /// Returns a refusal when the referenced relation is unavailable.
    fn resolve_relation(
        &self,
        expander: &mut PackExpander<'_>,
        name: RelationKeyRef<'_>,
    ) -> Result<ResolvedRelation, ExpandedFailure>;
}
