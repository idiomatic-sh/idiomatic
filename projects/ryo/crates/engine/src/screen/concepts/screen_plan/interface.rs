//! Read the projections, prerequisite relations and counts of a prepared screen.

use crate::screen::concepts::exact::types::{LocationColumn, Proof};
use ryo_plan::lower::types::BindingNumber;
use ryo_programs::TreeNeed;
use ryo_relations::catalog::types::Relation;
use ryo_table::table::types::Count;

/// Read the projections, prerequisite relations and counts of a prepared screen.
pub trait ScreenPlan {
    /// One entry per root in emit order. Preserve gaps so masks stay aligned.
    fn root_columns(
        &self,
        binding: BindingNumber,
    ) -> impl Iterator<Item = Proof<&[LocationColumn]>>;

    /// The relations to fill in one provider call before the checks pass runs.
    #[must_use = "Fill these relations ahead of checks when scheduling provider reads."]
    fn asked_first(&self) -> &[Relation];

    /// The screen's projection demand to union with the binding's base reads.
    #[must_use = "Union these TreeNeeds with the binding's execution tree demands."]
    fn tree_needs(&self, binding: BindingNumber) -> &[TreeNeed];

    /// Number of first requirement insertions performed during this preparation.
    #[must_use = "Read the requirement_programs count into owner preparation counters."]
    fn requirement_programs(&self) -> Count;

    /// Number of exact root certificates proved during this preparation.
    #[must_use = "Read the certified_roots count into owner preparation bound_proofs counters."]
    fn certified_roots(&self) -> Count;
}
