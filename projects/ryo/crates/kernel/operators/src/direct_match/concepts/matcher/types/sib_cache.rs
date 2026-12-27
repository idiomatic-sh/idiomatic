//! Zero-per-bucket-allocation flat CSR sibling key hash cache types and sealing logic.

use super::super::constants::{SCRATCH_RETAIN_CAP, SIBLING_INDEX_SLOTS};
use super::{DirectItemsGranularity, KeyHash, RootNode};
use crate::direct_match::concepts::vm_ir::schema::EdgeId;
use rustc_hash::FxHashMap;
use ryo_language::connection::errors::WalkError;
use ryo_language::{Count, Flag};
use std::collections::hash_map::Entry;
use std::slice;

/// Sentinel link index terminating a multi-entry sibling bucket build chain.
pub(in super::super) const NO_SIB_LINK: u32 = u32::MAX;

/// One build-time intrusive posting link for a sibling bucket with 3+ items.
#[derive(Clone, Copy)]
pub(in super::super) struct SibBuildLink {
    /// Direct-item candidate index in the parent's direct-items list.
    pub(in super::super) cand_idx: Count,
    /// Next link index in `SiblingKeyCache::build_links`, or `NO_SIB_LINK` at tail.
    pub(in super::super) next: u32,
}

/// Build-time header tracking a multi-entry (3+) sibling bucket prior to CSR sealing.
#[derive(Clone, Copy)]
pub(in super::super) struct SibBuildHead {
    /// Bucket hash key updated to `SiblingBucket::Span` during sealing.
    pub(in super::super) key: KeyHash,
    /// First candidate index recorded for this bucket.
    pub(in super::super) first: Count,
    /// Second candidate index recorded for this bucket.
    pub(in super::super) second: Count,
    /// Index of the third entry's link in `SiblingKeyCache::build_links`.
    pub(in super::super) head: u32,
    /// Index of the tail link in `SiblingKeyCache::build_links`.
    pub(in super::super) tail: u32,
    /// Total number of deduplicated entries in this bucket (`>= 3`).
    pub(in super::super) len: u32,
    /// Most recently appended candidate index for O(1) deduplication.
    pub(in super::super) last_idx: Count,
}

/// Cache key identifying a `(parent_node, edge_id, mode)` sibling hash index.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in super::super) struct SiblingIndexTag<Node> {
    /// Parent AST node owning the sibling list.
    pub(in super::super) owner: RootNode<Node>,
    /// Compiled edge identifier distinguishing key definitions.
    pub(in super::super) edge: EdgeId,
    /// Direct-items granularity under which item indices were computed.
    pub(in super::super) granularity: DirectItemsGranularity,
}

/// Copy-only bucket descriptor for a hashed sibling key (zero per-bucket heap allocations).
#[derive(Clone, Copy)]
pub(in super::super) enum SiblingBucket {
    /// Exactly one sibling item index hashes to this bucket.
    One(Count),
    /// Exactly two distinct sibling item indices hash to this bucket.
    Two([Count; 2]),
    /// Temporary build-time handle referencing `SiblingKeyCache::build_heads[head_idx]` (3+ items).
    Building {
        /// Index into `SiblingKeyCache::build_heads`.
        head_idx: u32,
    },
    /// Sealed contiguous slice `bucket_entries[start..start + len]` (3+ items).
    Span {
        /// Inclusive start offset into `SiblingKeyIndex::bucket_entries`.
        start: u32,
        /// Number of sorted candidate indices in this bucket.
        len: u32,
    },
}

/// One slot in the sibling key hash LRU cache.
pub(in super::super) struct SiblingKeyIndex<Node> {
    /// Tag identifying which parent, edge, and mode built this index.
    pub(in super::super) tag: SiblingIndexTag<Node>,
    /// Hash buckets mapping `KeyHash` to inline or CSR direct-item indices.
    pub(in super::super) buckets: FxHashMap<KeyHash, SiblingBucket>,
    /// Flat CSR backing array storing sealed multi-entry (3+) bucket slices.
    pub(in super::super) bucket_entries: Vec<Count>,
    /// Raised when at least two items share a hash bucket.
    pub(in super::super) has_any_duplicate: Flag,
    /// Monotonic LRU tick of the most recent access.
    pub(in super::super) last_used: u64,
    /// Monotonic build generation incremented whenever this slot is populated.
    pub(in super::super) build_gen: u64,
    /// Active `build_sibling_index` nesting depth pinning this slot against eviction.
    pub(in super::super) build_depth: u16,
}

impl<Node> SiblingKeyIndex<Node> {
    /// Borrow the sorted candidate-index slice for a sealed `bucket` without copying.
    #[inline]
    pub(in super::super) fn bucket_slice<'a>(
        &'a self,
        bucket: &'a SiblingBucket,
    ) -> Result<&'a [Count], WalkError> {
        match bucket {
            SiblingBucket::One(single) => Ok(slice::from_ref(single)),
            SiblingBucket::Two(pair) => Ok(pair.as_slice()),
            SiblingBucket::Span { start, len } => {
                let lo = usize::try_from(*start).ok().ok_or(WalkError::Library)?;
                let count = usize::try_from(*len).ok().ok_or(WalkError::Library)?;
                let hi = lo.checked_add(count).ok_or(WalkError::Library)?;
                self.bucket_entries.get(lo..hi).ok_or(WalkError::Library)
            }
            SiblingBucket::Building { .. } => Err(WalkError::Library),
        }
    }
}

/// Result of selecting a slot in `SiblingKeyCache`.
#[derive(Clone, Copy)]
pub(in super::super) struct SlotSelect {
    /// Index of the selected slot in `SiblingKeyCache::slots`.
    pub(in super::super) idx: Count,
    /// Raised when the selected slot already matched the requested tag.
    pub(in super::super) hit: Flag,
}

/// Sibling key hash LRU cache owned by `MatcherState`.
pub(in super::super) struct SiblingKeyCache<Node> {
    /// Fixed-size array of sibling hash index slots.
    pub(in super::super) slots: [SiblingKeyIndex<Node>; SIBLING_INDEX_SLOTS],
    /// Re-entrant build-time posting links for 3+ entry sibling buckets.
    pub(in super::super) build_links: Vec<SibBuildLink>,
    /// Re-entrant build-time multi-entry sibling bucket headers.
    pub(in super::super) build_heads: Vec<SibBuildHead>,
    /// Monotonic LRU access counter.
    pub(in super::super) lru_tick: u64,
    /// Monotonic build generation counter assigned when any slot is populated.
    pub(in super::super) next_gen: u64,
}

impl<Node> SiblingKeyCache<Node> {
    /// Insert one concrete hash for item index `cand_idx` into `slots[kslot]` in a single hash probe.
    #[inline]
    pub(in super::super) fn insert_one_hash(
        &mut self,
        kslot: usize,
        hash_val: KeyHash,
        cand_idx: Count,
    ) -> Result<(), WalkError> {
        let idx_slot = self.slots.get_mut(kslot).ok_or(WalkError::Library)?;
        match idx_slot.buckets.entry(hash_val) {
            Entry::Vacant(vacant) => {
                let _: &mut SiblingBucket = vacant.insert(SiblingBucket::One(cand_idx));
            }
            Entry::Occupied(mut occupied) => {
                idx_slot.has_any_duplicate = Flag::Raised;
                let entry = occupied.get_mut();
                match *entry {
                    SiblingBucket::One(first) => {
                        if first != cand_idx {
                            *entry = SiblingBucket::Two([first, cand_idx]);
                        }
                    }
                    SiblingBucket::Two([first, second]) => {
                        if second != cand_idx {
                            let link_idx = u32::try_from(self.build_links.len())
                                .ok()
                                .ok_or(WalkError::Library)?;
                            self.build_links.push(SibBuildLink {
                                cand_idx,
                                next: NO_SIB_LINK,
                            });
                            let head_idx = u32::try_from(self.build_heads.len())
                                .ok()
                                .ok_or(WalkError::Library)?;
                            self.build_heads.push(SibBuildHead {
                                key: hash_val,
                                first,
                                second,
                                head: link_idx,
                                tail: link_idx,
                                len: 3,
                                last_idx: cand_idx,
                            });
                            *entry = SiblingBucket::Building { head_idx };
                        }
                    }
                    SiblingBucket::Building { head_idx } => {
                        let hpos = usize::try_from(head_idx).ok().ok_or(WalkError::Library)?;
                        let head = self.build_heads.get_mut(hpos).ok_or(WalkError::Library)?;
                        if head.last_idx != cand_idx {
                            let link_idx = u32::try_from(self.build_links.len())
                                .ok()
                                .ok_or(WalkError::Library)?;
                            let prev_tail =
                                usize::try_from(head.tail).ok().ok_or(WalkError::Library)?;
                            self.build_links.push(SibBuildLink {
                                cand_idx,
                                next: NO_SIB_LINK,
                            });
                            let tail_link = self
                                .build_links
                                .get_mut(prev_tail)
                                .ok_or(WalkError::Library)?;
                            tail_link.next = link_idx;
                            head.tail = link_idx;
                            head.last_idx = cand_idx;
                            head.len = head.len.checked_add(1).ok_or(WalkError::Library)?;
                        }
                    }
                    SiblingBucket::Span { .. } => return Err(WalkError::Library),
                }
            }
        }
        Ok(())
    }

    /// Rewind re-entrant build scratch buffers back to `(base_heads, base_links)` with bounded retention.
    #[inline]
    pub(in super::super) fn rewind_build_scratch(&mut self, base_heads: usize, base_links: usize) {
        self.build_heads.truncate(base_heads);
        if base_heads == 0 && self.build_heads.capacity() > SCRATCH_RETAIN_CAP {
            self.build_heads.shrink_to(SCRATCH_RETAIN_CAP);
        }
        self.build_links.truncate(base_links);
        if base_links == 0 && self.build_links.capacity() > SCRATCH_RETAIN_CAP {
            self.build_links.shrink_to(SCRATCH_RETAIN_CAP);
        }
    }

    /// Materialize all multi-entry (3+) buckets recorded since `(base_heads, base_links)` into flat CSR storage.
    pub(in super::super) fn seal_buckets(
        &mut self,
        kslot: usize,
        base_heads: usize,
        base_links: usize,
    ) -> Result<(), WalkError> {
        let res = self.seal_buckets_inner(kslot, base_heads);
        self.rewind_build_scratch(base_heads, base_links);
        res
    }

    /// Inner sealing loop packing multi-entry buckets contiguously into `slots[kslot].bucket_entries`.
    fn seal_buckets_inner(&mut self, kslot: usize, base_heads: usize) -> Result<(), WalkError> {
        let heads = self
            .build_heads
            .get(base_heads..)
            .ok_or(WalkError::Library)?;
        if heads.is_empty() {
            return Ok(());
        }
        let idx_slot = self.slots.get_mut(kslot).ok_or(WalkError::Library)?;
        for head in heads {
            let start = u32::try_from(idx_slot.bucket_entries.len())
                .ok()
                .ok_or(WalkError::Library)?;
            let count = usize::try_from(head.len).ok().ok_or(WalkError::Library)?;
            idx_slot.bucket_entries.reserve(count);
            idx_slot.bucket_entries.push(head.first);
            idx_slot.bucket_entries.push(head.second);
            let mut cur = head.head;
            while cur != NO_SIB_LINK {
                let lpos = usize::try_from(cur).ok().ok_or(WalkError::Library)?;
                let link = self
                    .build_links
                    .get(lpos)
                    .copied()
                    .ok_or(WalkError::Library)?;
                idx_slot.bucket_entries.push(link.cand_idx);
                cur = link.next;
            }
            let bucket = idx_slot
                .buckets
                .get_mut(&head.key)
                .ok_or(WalkError::Library)?;
            *bucket = SiblingBucket::Span {
                start,
                len: head.len,
            };
        }
        Ok(())
    }
}
