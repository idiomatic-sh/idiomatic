//! Stack-backed capture-slot buffer operations eliminating heap allocations for small clauses.

use super::super::constants::INLINE_SLOTS_CAP;
use super::super::schema::SlotsBacking;
use super::super::types::BoundSlotsBuf;
use crate::direct_match::concepts::program_ir::schema::{AncKindsRef, DirectBoundNode};
use crate::direct_match::schema::{BoundSlot, NodeIdentity};
use ryo_language::{Count, KindBits, Offset};

/// Construct a neutral placeholder `BoundSlot` without `Default` or `unsafe`.
#[inline]
const fn empty_bound_slot<Node>() -> BoundSlot<Node> {
    BoundSlot {
        slot: Count(0),
        id: NodeIdentity {
            start: Offset(0),
            end: Offset(0),
            kind: KindBits(0),
        },
        start: Offset(0),
        end: Offset(0),
        field_index: Count(0),
        node: DirectBoundNode::Leaf,
        anc_ref: AncKindsRef::None,
    }
}

/// Construct an empty inline `BoundSlotsBuf` with zero heap allocation.
#[inline]
pub(super) const fn new_bound_slots_buf<Node>() -> BoundSlotsBuf<Node>
where
    Node: Copy,
{
    BoundSlotsBuf {
        inline: [empty_bound_slot(); INLINE_SLOTS_CAP],
        inline_len: Count(0),
        overflow: Vec::new(),
        backing: SlotsBacking::Inline,
    }
}

impl<Node> BoundSlotsBuf<Node>
where
    Node: Copy,
{
    /// Return the number of currently bound capture slots without slice bounds checking.
    #[inline]
    pub(super) const fn len(&self) -> Count {
        match self.backing {
            SlotsBacking::Inline => self.inline_len,
            SlotsBacking::Heap => Count(self.overflow.len()),
        }
    }

    /// Borrow all live bound slots as one contiguous slice.
    #[inline]
    pub(super) fn as_slice(&self) -> &[BoundSlot<Node>] {
        match self.backing {
            SlotsBacking::Inline => match self.inline.get(..self.inline_len.0) {
                Some(slice) => slice,
                None => &[],
            },
            SlotsBacking::Heap => self.overflow.as_slice(),
        }
    }

    /// Promote the current inline prefix into `overflow` before writing past `INLINE_SLOTS_CAP`.
    #[cold]
    #[inline(never)]
    fn promote_to_heap(&mut self, extra: Count) {
        self.overflow.clear();
        let target = self.inline_len.0.saturating_add(extra.0);
        if self.overflow.capacity() > target {
            self.overflow.shrink_to(target);
        }
        self.overflow.reserve(target);
        if let Some(prefix) = self.inline.get(..self.inline_len.0) {
            self.overflow.extend_from_slice(prefix);
        }
        self.backing = SlotsBacking::Heap;
    }

    /// Append one bound capture slot.
    #[inline]
    pub(super) fn push(&mut self, bound: BoundSlot<Node>) {
        match self.backing {
            SlotsBacking::Inline => {
                if let Some(dst) = self.inline.get_mut(self.inline_len.0) {
                    *dst = bound;
                    self.inline_len.0 += 1;
                } else {
                    self.promote_to_heap(Count(1));
                    self.overflow.push(bound);
                }
            }
            SlotsBacking::Heap => self.overflow.push(bound),
        }
    }

    /// Append all bound capture slots from `src`.
    #[inline]
    pub(super) fn extend_from_slice(&mut self, src: &[BoundSlot<Node>]) {
        if src.is_empty() {
            return;
        }
        match self.backing {
            SlotsBacking::Inline => {
                let Some(next_len) = self.inline_len.0.checked_add(src.len()) else {
                    self.promote_to_heap(Count(src.len()));
                    self.overflow.extend_from_slice(src);
                    return;
                };
                if let Some(dst) = self.inline.get_mut(self.inline_len.0..next_len) {
                    dst.copy_from_slice(src);
                    self.inline_len = Count(next_len);
                } else {
                    self.promote_to_heap(Count(src.len()));
                    self.overflow.extend_from_slice(src);
                }
            }
            SlotsBacking::Heap => self.overflow.extend_from_slice(src),
        }
    }

    /// Truncate the live slot stack back to `len`.
    #[inline]
    pub(super) fn truncate(&mut self, len: Count) {
        match self.backing {
            SlotsBacking::Inline => {
                self.inline_len = Count(self.inline_len.0.min(len.0));
            }
            SlotsBacking::Heap => {
                self.overflow.truncate(len.0);
                if len.0 == 0 {
                    self.inline_len = Count(0);
                    self.backing = SlotsBacking::Inline;
                }
            }
        }
    }

    /// Clear all live slots and cap retained overflow capacity at `retain_cap`.
    #[inline]
    pub(super) fn clear_bounded(&mut self, retain_cap: Count) {
        self.inline_len = Count(0);
        self.backing = SlotsBacking::Inline;
        self.overflow.clear();
        if self.overflow.capacity() > retain_cap.0 {
            self.overflow.shrink_to(retain_cap.0);
        }
    }
}
