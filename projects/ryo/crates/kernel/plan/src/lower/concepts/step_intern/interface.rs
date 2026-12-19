//! Intern operations for the selected lowering graph.
use crate::expansion::types::ExpandedFailure;
use crate::expansion::types::ExpandedPack;
use crate::expansion::types::PlanRelation;
use crate::lower::concepts::step_intern::types::RelationKey;
use crate::lower::errors::PlanError;
use crate::lower::types::SharedPlanData;
use crate::lower::types::{PackPrograms, Plan};
use rustc_hash::FxHashMap;
use ryo_operators::operator_catalog::types::OperatorCall;
use ryo_operators::steps::types::RelationInput;
use ryo_table::table::schema::Shape;
use ryo_table::table::types::Count;

/// Remap pack-local `RelationInput` indices into load-wide `plan_relations`.
pub trait StepInternServicePort {
    /// Intern `Capture` separators and shared literal payloads across `steps`.
    fn intern_steps(
        &self,
        shared: &mut SharedPlanData,
        steps: &mut [OperatorCall],
        shapes: &[Shape],
    );
    /// Convert an [`ExpandedFailure`] into its public [`PlanError`].
    fn failure_to_plan_error(&self, failure: &ExpandedFailure) -> PlanError;
    /// Record the observing pack's refusal in rule order.
    fn record_observing_pack_refusal(
        &self,
        pack: &PackPrograms,
        expanded: &ExpandedPack,
        plan: &mut Plan,
    ) -> Count;
    /// Remap pack-local `RelationInput` indices into load-wide `plan_relations`.
    fn remap_pack_relations(
        &self,
        expanded: &mut ExpandedPack,
        plan_relations: &mut Vec<PlanRelation>,
        relation_map: &mut FxHashMap<RelationKey, RelationInput>,
    );
}
