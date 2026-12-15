//! Publish the original binding order after merging a plan.
use super::types::{BindingSlot, MergedBuild, PublishedEntry};
use crate::bind::concepts::classification::types::PreparedAttempt;
/// Reconcile worker-plan results and refused bindings.
pub(crate) trait BindingMergeServicePort: Send + Sync {
    /// Publish successful attempts, early refusals and partial preparation faults.
    fn publish_entries(
        &self,
        slots: Vec<BindingSlot>,
        attempts: Vec<PreparedAttempt>,
        build: &MergedBuild,
    ) -> Vec<PublishedEntry>;
}
