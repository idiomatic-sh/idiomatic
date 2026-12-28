//! Flat contiguous per-pass arena for structurally matched candidates (`HitSlab`).

use super::internal::{AncKindsRef, DirectBoundNode, SlotAncCount};
use super::{BoundSlot, ClauseId, NodeIdentity};
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_tree::schema::NodeFacts;
use ryo_language::{Count, Flag};

/// Compact 16-byte header for one structurally matched candidate stored inside [`HitSlab`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HitHeader {
    /// Zero-based clause ordinal that produced this candidate.
    pub(crate) clause: ClauseId,
    /// Inclusive start index into `HitSlab::bindings`.
    pub(crate) bindings_start: u32,
    /// Number of bound capture slots in `HitSlab::bindings`.
    pub(crate) bindings_len: u16,
    /// Inclusive start index into `HitSlab::anc_counts`.
    pub(crate) anc_start: u32,
    /// Number of precomputed `SlotAncCount` entries in `HitSlab::anc_counts`.
    pub(crate) anc_len: u16,
}

/// Flat contiguous per-pass arena storing structural hits with zero per-hit heap allocations.
#[derive(Clone, Debug)]
pub struct HitSlab<Node> {
    /// Per-hit headers referencing contiguous slices in `bindings` and `anc_counts`.
    pub(crate) headers: Vec<HitHeader>,
    /// Flat contiguous array of bound capture slots across all hits in this pass.
    pub(crate) bindings: Vec<BoundSlot<Node>>,
    /// Flat contiguous array of precomputed `ancestor_count` values across all hits in this pass.
    pub(crate) anc_counts: Vec<SlotAncCount>,
}

impl<Node> HitSlab<Node> {
    /// Construct an empty flat hit slab with zero eager heap allocations.
    #[inline]
    #[must_use]
    pub(crate) const fn new() -> Self {
        Self {
            headers: Vec::new(),
            bindings: Vec::new(),
            anc_counts: Vec::new(),
        }
    }

    /// Construct a hit slab backed by recycled `headers` and `anc_counts` buffers.
    #[inline]
    pub(crate) const fn from_recycled(
        headers: Vec<HitHeader>,
        anc_counts: Vec<SlotAncCount>,
    ) -> Self {
        Self {
            headers,
            bindings: Vec::new(),
            anc_counts,
        }
    }

    /// Reclaim and capacity-cap the `Node`-free `headers` and `anc_counts` buffers for worker reuse.
    #[inline]
    pub(crate) fn into_recycled_parts(
        mut self,
        max_headers: usize,
        max_anc: usize,
    ) -> (Vec<HitHeader>, Vec<SlotAncCount>) {
        self.headers.clear();
        if self.headers.capacity() > max_headers {
            self.headers.shrink_to(max_headers);
        }
        self.anc_counts.clear();
        if self.anc_counts.capacity() > max_anc {
            self.anc_counts.shrink_to(max_anc);
        }
        (self.headers, self.anc_counts)
    }

    /// Number of emitted structural hits currently stored in this slab.
    #[inline]
    #[must_use]
    pub(crate) const fn len(&self) -> usize {
        self.headers.len()
    }

    /// Current allocated capacity of the `headers` vector (for bounded-slab verification).
    #[inline]
    #[must_use]
    pub fn headers_capacity(&self) -> usize {
        self.headers.capacity()
    }

    /// Current allocated capacity of the `bindings` vector (for bounded-slab verification).
    #[inline]
    #[must_use]
    pub fn bindings_capacity(&self) -> usize {
        self.bindings.capacity()
    }

    /// Report whether this slab contains zero structural hits.
    #[inline]
    #[must_use]
    pub(crate) const fn is_empty(&self) -> Flag {
        if self.headers.is_empty() {
            Flag::Raised
        } else {
            Flag::Lowered
        }
    }

    /// Borrow all recorded hit headers in emission order.
    #[inline]
    #[must_use]
    pub fn headers(&self) -> &[HitHeader] {
        &self.headers
    }

    /// Mutably borrow all recorded hit headers (for in-place header reordering).
    #[inline]
    pub fn headers_mut(&mut self) -> &mut [HitHeader] {
        &mut self.headers
    }

    /// Release `bindings` memory immediately after evaluator consumption (reducing mega-hit peak RSS
    /// before final deduplication allocates the output finding vector).
    #[inline]
    pub fn release_bindings(&mut self) {
        self.headers.clear();
        self.bindings = Vec::new();
        self.anc_counts.clear();
    }

    /// Clear all stored hits while capping retained capacities to bound worker RSS.
    #[inline]
    pub fn clear_bounded(&mut self, max_headers: usize, max_bindings: usize, max_anc: usize) {
        self.headers.clear();
        if self.headers.capacity() > max_headers {
            self.headers.shrink_to(max_headers);
        }
        self.bindings.clear();
        if self.bindings.capacity() > max_bindings {
            self.bindings.shrink_to(max_bindings);
        }
        self.anc_counts.clear();
        if self.anc_counts.capacity() > max_anc {
            self.anc_counts.shrink_to(max_anc);
        }
    }

    /// Borrow the contiguous bound-slot slice belonging to `header`.
    ///
    /// # Errors
    /// Returns [`WalkError::Library`] if `header`'s binding range is out of bounds.
    #[inline]
    pub fn bindings_of(&self, header: HitHeader) -> Result<&[BoundSlot<Node>], WalkError> {
        let Ok(lo) = usize::try_from(header.bindings_start) else {
            return Err(WalkError::Library);
        };
        let hi = lo
            .checked_add(usize::from(header.bindings_len))
            .ok_or(WalkError::Library)?;
        self.bindings.get(lo..hi).ok_or(WalkError::Library)
    }

    /// Borrow the contiguous precomputed `SlotAncCount` slice belonging to `header`.
    ///
    /// # Errors
    /// Returns [`WalkError::Library`] if `header`'s ancestor-count range is out of bounds.
    #[inline]
    pub(crate) fn anc_counts_of(&self, header: HitHeader) -> Result<&[SlotAncCount], WalkError> {
        let Ok(lo) = usize::try_from(header.anc_start) else {
            return Err(WalkError::Library);
        };
        let hi = lo
            .checked_add(usize::from(header.anc_len))
            .ok_or(WalkError::Library)?;
        self.anc_counts.get(lo..hi).ok_or(WalkError::Library)
    }

    /// Append one single-root structural hit directly from DAG dispatch with zero `VmRun` or `anc_pool` work.
    #[inline]
    pub(crate) fn push_single_root(
        &mut self,
        clause: ClauseId,
        slot: Count,
        node: Node,
        facts: NodeFacts,
    ) -> Result<(), WalkError>
    where
        Node: Copy,
    {
        let Ok(bindings_start) = u32::try_from(self.bindings.len()) else {
            return Err(WalkError::Library);
        };
        let Ok(anc_start) = u32::try_from(self.anc_counts.len()) else {
            return Err(WalkError::Library);
        };
        if self.bindings.capacity() == 0 {
            self.bindings.reserve(16);
        }
        self.bindings.push(BoundSlot {
            slot,
            id: NodeIdentity {
                start: facts.span.start,
                end: facts.span.end,
                kind: facts.kind,
            },
            start: facts.span.start,
            end: facts.span.end,
            field_index: Count(usize::MAX),
            node: DirectBoundNode::Node(node),
            anc_ref: AncKindsRef::None,
        });
        self.headers.push(HitHeader {
            clause,
            bindings_start,
            bindings_len: 1,
            anc_start,
            anc_len: 0,
        });
        Ok(())
    }

    /// Append one DAG-direct hit with pre-built `slots` and zero `anc_counts` entries.
    #[inline]
    pub(crate) fn push_direct_slots(
        &mut self,
        clause: ClauseId,
        slots: &[BoundSlot<Node>],
    ) -> Result<(), WalkError>
    where
        Node: Copy,
    {
        let Ok(bindings_start) = u32::try_from(self.bindings.len()) else {
            return Err(WalkError::Library);
        };
        let Ok(bindings_len) = u16::try_from(slots.len()) else {
            return Err(WalkError::Library);
        };
        let Ok(anc_start) = u32::try_from(self.anc_counts.len()) else {
            return Err(WalkError::Library);
        };
        if self.bindings.capacity() == 0 && !slots.is_empty() {
            self.bindings.reserve(slots.len().max(16));
        }
        self.bindings.extend_from_slice(slots);
        self.headers.push(HitHeader {
            clause,
            bindings_start,
            bindings_len,
            anc_start,
            anc_len: 0,
        });
        Ok(())
    }

    /// Append one structural hit directly from VM `slots` and flat `anc_pool` with zero per-hit heap allocations.
    #[inline]
    pub(crate) fn push_from_pool(
        &mut self,
        clause: ClauseId,
        slots: &[BoundSlot<Node>],
        anc_pool: &[SlotAncCount],
    ) -> Result<(), WalkError>
    where
        Node: Copy,
    {
        let Ok(bindings_start) = u32::try_from(self.bindings.len()) else {
            return Err(WalkError::Library);
        };
        let Ok(bindings_len) = u16::try_from(slots.len()) else {
            return Err(WalkError::Library);
        };
        let anc_start_usize = self.anc_counts.len();
        let Ok(anc_start) = u32::try_from(anc_start_usize) else {
            return Err(WalkError::Library);
        };
        for bound in slots {
            if let AncKindsRef::Range { start, len } = bound.anc_ref {
                let Ok(lo) = usize::try_from(start) else {
                    return Err(WalkError::Library);
                };
                let hi = lo.checked_add(usize::from(len)).ok_or(WalkError::Library)?;
                let slice = anc_pool.get(lo..hi).ok_or(WalkError::Library)?;
                self.anc_counts.extend_from_slice(slice);
            }
        }
        let Ok(anc_len) = u16::try_from(self.anc_counts.len().saturating_sub(anc_start_usize))
        else {
            return Err(WalkError::Library);
        };
        if self.bindings.capacity() == 0 && !slots.is_empty() {
            self.bindings.reserve(slots.len().max(16));
        }
        self.bindings.extend_from_slice(slots);
        self.headers.push(HitHeader {
            clause,
            bindings_start,
            bindings_len,
            anc_start,
            anc_len,
        });
        Ok(())
    }

    /// Append one test-constructed hit from explicit `bindings` and `anc_counts` slices.
    #[cfg(test)]
    pub(crate) fn push_raw(
        &mut self,
        clause: ClauseId,
        bindings: &[BoundSlot<Node>],
        anc_counts: &[SlotAncCount],
    ) -> Result<(), WalkError>
    where
        Node: Copy,
    {
        let Ok(bindings_start) = u32::try_from(self.bindings.len()) else {
            return Err(WalkError::Library);
        };
        let Ok(bindings_len) = u16::try_from(bindings.len()) else {
            return Err(WalkError::Library);
        };
        let Ok(anc_start) = u32::try_from(self.anc_counts.len()) else {
            return Err(WalkError::Library);
        };
        let Ok(anc_len) = u16::try_from(anc_counts.len()) else {
            return Err(WalkError::Library);
        };
        self.bindings.extend_from_slice(bindings);
        self.anc_counts.extend_from_slice(anc_counts);
        self.headers.push(HitHeader {
            clause,
            bindings_start,
            bindings_len,
            anc_start,
            anc_len,
        });
        Ok(())
    }
}
