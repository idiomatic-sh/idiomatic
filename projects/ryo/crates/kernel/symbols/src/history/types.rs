//! Internal radix traversal and page publication states.

use crate::lookup::types::{
    CollisionId, CompactEntry, FragmentHistory, MembershipEdge, OrdinaryEntry, SymbolSlots, TextId,
    VisibleSlots,
};
use hashbrown::hash_table::Iter;
use std::sync::Arc;
/// Number of low fingerprint bits already consumed by the page directory.
#[derive(Clone, Copy)]
pub(crate) struct HashShift(pub u32);

/// Index selected by a single four-bit directory digit.
#[derive(Clone, Copy)]
pub(crate) struct BranchDigit(pub usize);

/// A write-once leaf accepted the entry or needs to be split.
#[derive(Debug, PartialEq, Eq)]
pub(super) enum PageWrite {
    /// The ID has been published with release ordering.
    Stored,
    /// No unused cell is available to this writer.
    Full,
}

/// A record reachable in this collision lineage together with the limit its descendants inherit.
#[derive(Clone, Copy)]
pub(crate) struct VisibleRecord<'a> {
    /// Shared older record with this exact full hash.
    pub record: &'a Arc<CollisionId>,
    /// IDs at or above this limit belong to a later or different worker.
    pub limit: VisibleSlots,
}

/// Whether a snapshot continues its parent's writer family or forks a sibling.
#[derive(Copy, Clone, Debug)]
pub(crate) enum WriterLine {
    /// The first child may keep filling unused cells of its family.
    Continue,
    /// A sibling must publish into its own page family.
    Fork,
}

/// Loan of a sealed spelling block. Publishing can retain the block without copying its bytes.
#[derive(Debug)]
pub struct HistoryPart<'a> {
    /// The dictionary branch to which these slots belong.
    pub(crate) prior: &'a FragmentHistory,
    /// The unique next block supplied by that branch's writer.
    pub(crate) tail: &'a Arc<SymbolSlots>,
    /// Whether this publication continues or forks the page directory.
    pub(crate) line: WriterLine,
}

/// Outcome of inserting one hashed slot into a membership edge.
#[derive(Debug)]
pub(super) enum EdgeUpdate {
    /// Entry was appended in place to an owned leaf page.
    InPlace,
    /// Insertion produced a replacement edge for the caller to install.
    Replaced(MembershipEdge),
}

/// Remaining upper-bound cursor when walking historical segments from newest to oldest.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum HistoryCursor {
    /// Next segment lookup should resolve the block covering this ID.
    Through(TextId),
    /// All segments through slot zero have been yielded.
    Exhausted,
}

/// Borrowed segments from newest to oldest, without walking membership pages.
#[derive(Debug)]
pub struct HistoryParts<'a> {
    /// Frozen spelling directory for this branch.
    pub(super) history: &'a FragmentHistory,
    /// Last ID preceding the previously yielded segment.
    pub(super) through: HistoryCursor,
}

/// Ordinary entries in a sealed block. Reserved IDs do not participate in lookup.
#[derive(Debug)]
pub struct HistoryEntries<'a> {
    /// Bytes and ID origin shared by every slot in this block.
    pub(super) part: &'a SymbolSlots,
    /// Current bucket in the block's local index.
    pub(super) slots: HistorySlots<'a>,
}

/// The compact and wide representations keep the same local ID semantics.
#[derive(Debug)]
pub(super) enum HistorySlots<'a> {
    /// Local IDs in the small representation.
    Compact(Iter<'a, CompactEntry>),
    /// Local IDs in the full representation.
    Wide(Iter<'a, OrdinaryEntry>),
}
