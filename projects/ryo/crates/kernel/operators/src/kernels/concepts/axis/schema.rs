//! Generation-stamped open-addressed visited-node set for hierarchy axis traversals.
use rustc_hash::FxHasher;
use ryo_relations::cells::types::NodeId;
use ryo_table::table::schema::ColumnNumber;
use ryo_table::table::types::CellWord;
use std::hash::Hasher as _;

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

impl From<(NodeId, VisitedMask)> for VisitedIndex {
    /// Hash a `NodeId` into a power-of-two slot index without lossy casts.
    #[inline]
    fn from((node, mask): (NodeId, VisitedMask)) -> Self {
        let mut hasher = FxHasher::default();
        hasher.write_u64(u64::from(node));
        let mask_u64 = u64::try_from(mask.0).unwrap_or(0);
        Self(usize::try_from(hasher.finish() & mask_u64).unwrap_or(0))
    }
}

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

/// The physical hierarchy used by this traversal. Materialized edges may have multiple parents.
pub(super) enum AxisLinks {
    /// Read parents and children from the compact file tree up to the admitted extent.
    Tree(NodeId),
    /// Use the supplied edge rows when the worker does not own their tree.
    Rows {
        /// Column holding the parent identity.
        parent: ColumnNumber,
        /// Column holding the child identity.
        child: ColumnNumber,
    },
}

/// Membership strategy selected once per hierarchy traversal.
#[derive(Clone, Copy)]
pub(super) enum Domain<'a> {
    /// Native coverage includes every reached node.
    Universal,
    /// A small domain fits in a borrowed or stack-resident slice.
    Small(&'a [CellWord]),
    /// Consult the materialized domain reader's existing postings.
    Indexed(ColumnNumber),
}

/// Physical hierarchy and domain selected before a walk opens its readers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AxisPlan {
    /// No input demand was made for an empty primary.
    Empty,
    /// Both edge and domain readers must be supplied for nonempty input.
    Filled,
    /// Traverse only nodes owned by the current file.
    Own(TreeDomainCoverage),
    /// Traverse the entire native tree.
    Whole(TreeDomainCoverage),
}
