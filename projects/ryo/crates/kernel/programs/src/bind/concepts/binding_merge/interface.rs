//! Publish the original binding order after merging a plan.
use super::types::{BindingSlots, MergedBuild, PublishedEntries};
use crate::bind::concepts::classification::types::PreparedAttempts;
/// Reconcile worker-plan results and refused bindings.
pub trait BindingMergeServicePort: Send + Sync {
    /// Publish successful attempts, early refusals and partial preparation faults.
    fn publish_entries(
        &self,
        slots: BindingSlots,
        attempts: PreparedAttempts,
        build: &MergedBuild,
    ) -> PublishedEntries;
}
