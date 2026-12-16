//! Generation-stamped open-addressed visited-node set for hierarchy axis traversals.
use ryo_relations::cells::types::NodeId;

/// Maximum slot count retained in a local `VisitedNodes` table across start rows (8192 × 16B = 128 KiB).
pub(crate) const MAX_RETAINED_VISITED_SLOTS: usize = 8_192;

/// Initial power-of-two slot count when allocating `VisitedNodes`.
pub(crate) const INITIAL_VISITED_SLOTS: usize = 16;

/// Generation stamp invalidating `VisitedNodes` entries in O(1).
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) struct VisitEpoch(pub(crate) u32);

/// Count of nodes marked visited in the active epoch.
#[derive(Clone, Copy)]
pub(crate) struct VisitedCount(pub(crate) usize);

/// Power-of-two bitmask for open-addressed `VisitedNodes` slots.
#[derive(Clone, Copy)]
pub(crate) struct VisitedMask(pub(crate) usize);

/// Slot offset within a `VisitedNodes` buffer.
#[derive(Clone, Copy)]
pub(crate) struct VisitedIndex(pub(crate) usize);

/// Whether a node had already been visited during the current walk.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum NodeEncounter {
    /// First time visiting this node in the active epoch.
    FirstVisit,
    /// Node was already marked in the active epoch.
    AlreadyVisited,
}

/// One slot in the generation-stamped visited-node set.
#[derive(Clone, Copy)]
pub(crate) struct VisitedSlot {
    /// Generation stamp matching `VisitedNodes::visit_epoch` when occupied.
    pub(crate) visit_epoch: VisitEpoch,
    /// Node identity visited in that epoch.
    pub(crate) node: NodeId,
}

/// Generation-stamped open-addressed visited set that resets in O(1) without memsetting high-water tables.
pub(crate) struct VisitedNodes {
    /// Power-of-two slot buffer.
    pub(crate) node_slots: Vec<VisitedSlot>,
    /// Number of nodes inserted in the active epoch.
    pub(crate) visited_count: VisitedCount,
    /// Active epoch stamp (always >= 1 when live).
    pub(crate) visit_epoch: VisitEpoch,
}

impl Default for VisitedNodes {
    fn default() -> Self {
        Self {
            node_slots: Vec::new(),
            visited_count: VisitedCount(0),
            visit_epoch: VisitEpoch(1),
        }
    }
}
/// Whether an axis node's domain input covers every node reached over the native tree extent.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum TreeDomainCoverage {
    /// Domain admits every reached node; domain materialization can be skipped.
    Universal,
    /// Domain may filter reached nodes; domain input must be evaluated.
    Filtered,
}
