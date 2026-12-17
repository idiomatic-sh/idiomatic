//! Unfold operations for the selected lowering graph.
use crate::expansion::types::PlanRelation;
use crate::expansion::types::Steps;
use ryo_table::table::types::NameText;

/// enabling cross-rule CSE across direct-base and helper-projected queries).
pub trait UnfoldServicePort {
    /// Unfold single-source `Select` steps reading an unfiltered 1-to-1 `Select(Base, ..., Every)`
    /// projection so filtered scans read `Base` directly (eliminating dead unfiltered projections and
    /// enabling cross-rule CSE across direct-base and helper-projected queries).
    fn unfold_base_projections(
        &self,
        steps: &mut Steps,
        relations: &[PlanRelation],
        unique_keys: &[Option<NameText<'static>>],
    );
}
