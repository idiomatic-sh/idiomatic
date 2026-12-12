//! Persist bound steps with stable references to the shared value pools.
use super::types::PoolEncoder;
use crate::prepare::concepts::snapshot::types::BoundNodeSnapshot;
use crate::prepare::types::BoundNode;

/// Extract a complete sequence of steps before encoding prefix matchers.
pub(crate) trait StepSnapshots {
    /// Preserve the execution order and pool references of each step.
    fn snapshot_nodes(
        &self,
        nodes: &[BoundNode],
        pools: &mut PoolEncoder,
    ) -> Vec<BoundNodeSnapshot>;
}
