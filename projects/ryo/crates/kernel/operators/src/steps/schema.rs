//! Translate a plan's fixed-width identity into a native slice address.
use super::types::PlanNodeId;

/// Address of a node in a worker's or planner’s in-memory slice.
pub(crate) struct NodeAddress(pub usize);
impl From<PlanNodeId> for NodeAddress {
    fn from(node: PlanNodeId) -> Self {
        // Keep an unrepresentable ID out of bounds instead of truncating to a live node.
        Self(usize::try_from(u32::from(node)).unwrap_or(usize::MAX))
    }
}
