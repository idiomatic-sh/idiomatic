//! Persistent representation of compiled tree patterns.
use crate::prepare::concepts::prefix::types::TreePattern;
use crate::prepare::concepts::prefix_snapshot::types::TreePatternSnapshot;

/// Extract pattern registers, probes, and witness checks.
pub(crate) trait PatternSnapshots {
    /// Preserve all compiled anchor and traversal plans.
    fn snap_tree_pattern(&self, pat: &TreePattern) -> TreePatternSnapshot;
}
