//! Internal radix traversal and page publication states.

use crate::lookup::types::{CollisionId, VisibleSlots};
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
#[derive(Copy, Clone)]
pub(crate) enum WriterLine {
    /// The first child may keep filling unused cells of its family.
    Continue,
    /// A sibling must publish into its own page family.
    Fork,
}
