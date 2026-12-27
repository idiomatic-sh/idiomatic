//! Zero-`unsafe` stack-backed capture-slot buffer eliminating heap allocations for small clauses.

use crate::direct_match::schema::internal::{AncKindsRef, DirectBoundNode};
use crate::direct_match::schema::{BoundSlot, NodeIdentity};
use ryo_language::{Count, KindBits, Offset};
use std::ops::Deref;

/// Number of bound capture slots stored inline before promoting to the overflow vector.
const INLINE_SLOTS_CAP: usize = 4;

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

/// Active backing storage for [`BoundSlotsBuf`].
#[derive(Clone, Copy, PartialEq, Eq)]
enum SlotsBacking {
    /// Active entries live in `inline[..inline_len]` (zero heap allocation).
    Inline,
    /// Active entries live in `overflow` (for clauses exceeding 4 simultaneous bound slots).
    Heap,
}

/// Stack-backed capture-slot stack exposing one contiguous `&[BoundSlot<Node>]` with zero `unsafe`.
pub(in super::super) struct BoundSlotsBuf<Node> {
    /// Fixed inline array covering up to `INLINE_SLOTS_CAP` simultaneously bound slots.
    inline: [BoundSlot<Node>; INLINE_SLOTS_CAP],
    /// Number of valid entries in `inline` when `backing == SlotsBacking::Inline`.
    inline_len: usize,
    /// Heap overflow storage used only when a derivation exceeds `INLINE_SLOTS_CAP` slots.
    overflow: Vec<BoundSlot<Node>>,
    /// Which buffer currently holds the live slot entries.
    backing: SlotsBacking,
}

impl<Node> BoundSlotsBuf<Node>
where
    Node: Copy,
{
    /// Construct an empty inline buffer with zero heap allocation.
    #[inline]
    pub(in super::super) const fn new() -> Self {
        Self {
            inline: [empty_bound_slot(); INLINE_SLOTS_CAP],
            inline_len: 0,
            overflow: Vec::new(),
            backing: SlotsBacking::Inline,
        }
    }

    /// Return the number of currently bound capture slots without slice bounds checking.
    #[inline]
    pub(in super::super) const fn len(&self) -> usize {
        match self.backing {
            SlotsBacking::Inline => self.inline_len,
            SlotsBacking::Heap => self.overflow.len(),
        }
    }

    /// Borrow all live bound slots as one contiguous slice.
    #[inline]
    pub(in super::super) fn as_slice(&self) -> &[BoundSlot<Node>] {
        match self.backing {
            SlotsBacking::Inline => self.inline.get(..self.inline_len).unwrap_or(&[]),
            SlotsBacking::Heap => self.overflow.as_slice(),
        }
    }

    /// Promote the current inline prefix into `overflow` before writing past `INLINE_SLOTS_CAP`.
    #[cold]
    #[inline(never)]
    fn promote_to_heap(&mut self, extra: usize) {
        self.overflow.clear();
        self.overflow.reserve(self.inline_len.saturating_add(extra));
        if let Some(prefix) = self.inline.get(..self.inline_len) {
            self.overflow.extend_from_slice(prefix);
        }
        self.backing = SlotsBacking::Heap;
    }

    /// Append one bound capture slot.
    #[inline]
    pub(in super::super) fn push(&mut self, bound: BoundSlot<Node>) {
        match self.backing {
            SlotsBacking::Inline => {
                if let Some(dst) = self.inline.get_mut(self.inline_len) {
                    *dst = bound;
                    self.inline_len += 1;
                } else {
                    self.promote_to_heap(1);
                    self.overflow.push(bound);
                }
            }
            SlotsBacking::Heap => self.overflow.push(bound),
        }
    }

    /// Append all bound capture slots from `src`.
    #[inline]
    pub(in super::super) fn extend_from_slice(&mut self, src: &[BoundSlot<Node>]) {
        if src.is_empty() {
            return;
        }
        match self.backing {
            SlotsBacking::Inline => {
                let Some(next_len) = self.inline_len.checked_add(src.len()) else {
                    self.promote_to_heap(src.len());
                    self.overflow.extend_from_slice(src);
                    return;
                };
                if let Some(dst) = self.inline.get_mut(self.inline_len..next_len) {
                    dst.copy_from_slice(src);
                    self.inline_len = next_len;
                } else {
                    self.promote_to_heap(src.len());
                    self.overflow.extend_from_slice(src);
                }
            }
            SlotsBacking::Heap => self.overflow.extend_from_slice(src),
        }
    }

    /// Truncate the live slot stack back to `len`.
    #[inline]
    pub(in super::super) fn truncate(&mut self, len: usize) {
        match self.backing {
            SlotsBacking::Inline => {
                self.inline_len = self.inline_len.min(len);
            }
            SlotsBacking::Heap => {
                self.overflow.truncate(len);
                if len == 0 {
                    self.inline_len = 0;
                    self.backing = SlotsBacking::Inline;
                }
            }
        }
    }

    /// Clear all live slots and cap retained overflow capacity at `retain_cap`.
    #[inline]
    pub(in super::super) fn clear_bounded(&mut self, retain_cap: usize) {
        self.inline_len = 0;
        self.backing = SlotsBacking::Inline;
        self.overflow.clear();
        if self.overflow.capacity() > retain_cap {
            self.overflow.shrink_to(retain_cap);
        }
    }
}

impl<Node> Deref for BoundSlotsBuf<Node>
where
    Node: Copy,
{
    type Target = [BoundSlot<Node>];

    #[inline]
    fn deref(&self) -> &Self::Target {
        self.as_slice()
    }
}
