//! Flat contiguous per-pass structural hit batch storage (`MatchedHits`, `HitHeader`).

use crate::direct_match::concepts::program_ir::schema::SlotAncCount;
use crate::direct_match::concepts::vm_ir::schema::ClauseId;
use crate::direct_match::schema::BoundSlot;
use ryo_relations::table::types::Count;

/// Zero-based start index into a flat `MatchedHits` buffer.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct SlabStart(pub(crate) u32);

/// Element count for a contiguous slice inside a flat `MatchedHits` buffer.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct SlabLen(pub(crate) u16);

/// Compact 16-byte header for one structurally matched candidate stored inside [`MatchedHits`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HitHeader {
    /// Zero-based clause ordinal that produced this candidate.
    pub(crate) clause: ClauseId,
    /// Inclusive start index into `MatchedHits::bindings`.
    pub(crate) bindings_start: SlabStart,
    /// Number of bound capture slots in `MatchedHits::bindings`.
    pub(crate) bindings_len: SlabLen,
    /// Inclusive start index into `MatchedHits::anc_counts`.
    pub(crate) anc_start: SlabStart,
    /// Number of precomputed `SlotAncCount` entries in `MatchedHits::anc_counts`.
    pub(crate) anc_len: SlabLen,
}

/// Flat contiguous per-pass batch storing structural hits with zero per-hit heap allocations.
#[derive(Clone, Debug)]
pub struct MatchedHits<Node> {
    /// Per-hit headers referencing contiguous slices in `bindings` and `anc_counts`.
    pub(crate) headers: Vec<HitHeader>,
    /// Flat contiguous array of bound capture slots across all hits in this pass.
    pub(crate) bindings: Vec<BoundSlot<Node>>,
    /// Flat contiguous array of precomputed `ancestor_count` values across all hits in this pass.
    pub(crate) anc_counts: Vec<SlotAncCount>,
}

impl<Node> From<Count> for MatchedHits<Node> {
    #[inline]
    fn from(capacity: Count) -> Self {
        Self {
            headers: Vec::with_capacity(capacity.0),
            bindings: Vec::new(),
            anc_counts: Vec::new(),
        }
    }
}
