//! Bases operations for the selected lowering graph.
use crate::expansion::types::PlanRelation;
use crate::lower::concepts::projection_bases::types::ResolvedWorkerBase;
use crate::lower::types::MergeKeys;
use crate::lower::types::Plan;
use crate::lower::types::WorkerRule;
use ryo_operators::steps::types::RelationInput;

/// Resolve one `Base(rel_input)` for `worker_rule` into its [`ResolvedWorkerBase`].
pub trait ProjectionBasesServicePort {
    /// Look up native unique key column names for each relation in `relations`.
    fn collect_unique_keys(&self, relations: &[PlanRelation]) -> MergeKeys;
    /// Resolve one `Base(rel_input)` for `worker_rule` into its [`ResolvedWorkerBase`].
    fn resolve_worker_base(
        &self,
        plan: &Plan,
        worker_rule: &WorkerRule,
        rel_input: RelationInput,
    ) -> ResolvedWorkerBase;
}
