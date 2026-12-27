//! Subtree shard/owner lookup helpers and flat CSR bucket sealing for `descendant_keyed.rs`.

use super::super::super::constants::SCRATCH_RETAIN_CAP;
use super::super::super::types::{
    DescBucketRef, DescKeyCache, DescKeyIndex, EdgeShardList, NO_BY_START, OwnerInterval, ShardRef,
};
use crate::direct_walk::schema::AncestorFrame;
use ryo_language::connection::errors::WalkError;
use ryo_language::{ByteSpan, Count, Flag};

/// Outcome of locating a nested `owner_node` inside a shard's `owners` table.
pub(in super::super) enum OwnerLookup<Node> {
    /// Matching recorded interior owner interval found.
    Found(OwnerInterval<Node>),
    /// Owner was not recorded (meaning zero matching candidates inside its subtree).
    Absent,
}

/// Outcome of searching a sorted disjoint `ShardRef` slice for an enclosing shard.
pub(in super::super) enum CoverPos {
    /// Covering shard found at the given index.
    At(usize),
    /// No shard covers the target span.
    None,
}

/// Return `Flag::Raised` if `target` appears in either `base_ancestors` or `extra_ancestors`.
#[inline]
pub(in super::super) fn is_ancestor_node<Node>(
    target: &Node,
    base_ancestors: &[AncestorFrame<Node>],
    extra_ancestors: &[AncestorFrame<Node>],
) -> Flag
where
    Node: PartialEq,
{
    if extra_ancestors.iter().any(|frame| &frame.node == target)
        || base_ancestors.iter().any(|frame| &frame.node == target)
    {
        Flag::Raised
    } else {
        Flag::Lowered
    }
}

/// Return `Flag::Raised` if `outer` byte-contains `inner`.
#[inline]
pub(in super::super) const fn span_covers(outer: ByteSpan, inner: ByteSpan) -> Flag {
    if outer.start.0 <= inner.start.0 && inner.end.0 <= outer.end.0 {
        Flag::Raised
    } else {
        Flag::Lowered
    }
}

/// Locate a shard in sorted disjoint `shards` whose span covers `span` in O(1) preorder / O(log S) general.
pub(in super::super) fn find_covering_shard<Node>(
    shards: &[ShardRef<Node>],
    span: ByteSpan,
) -> CoverPos {
    let Some(last) = shards.last() else {
        return CoverPos::None;
    };
    if span_covers(last.span, span) == Flag::Raised {
        return CoverPos::At(shards.len() - 1);
    }
    if span.start.0 >= last.span.end.0 {
        return CoverPos::None;
    }
    let pos = shards.partition_point(|shard| shard.span.start.0 <= span.start.0);
    if pos > 0
        && let Some(cand) = shards.get(pos - 1)
        && span_covers(cand.span, span) == Flag::Raised
    {
        return CoverPos::At(pos - 1);
    }
    CoverPos::None
}

/// Locate `owner_node` inside `idx_slot.owners` in O(log K) via monotonic or secondary start-sorted binary search.
pub(in super::super) fn lookup_owner_in_slot<Node>(
    idx_slot: &DescKeyIndex<Node>,
    owner_node: Node,
    owner_start: u32,
) -> Result<OwnerLookup<Node>, WalkError>
where
    Node: Copy + PartialEq,
{
    if idx_slot.owners.is_empty() {
        return Ok(OwnerLookup::Absent);
    }
    if idx_slot.owners_monotonic == Flag::Raised {
        let pos = idx_slot
            .owners
            .partition_point(|entry| entry.start < owner_start);
        if let Some(tail) = idx_slot.owners.get(pos..) {
            for &entry in tail {
                if entry.start != owner_start {
                    break;
                }
                if entry.node == owner_node {
                    return Ok(OwnerLookup::Found(entry));
                }
            }
        }
        return Ok(OwnerLookup::Absent);
    }
    let mut err_seen = Flag::Lowered;
    let pos = idx_slot.owners_by_start.partition_point(|&idx_u32| {
        if let Ok(idx) = usize::try_from(idx_u32)
            && let Some(entry) = idx_slot.owners.get(idx)
        {
            entry.start < owner_start
        } else {
            err_seen = Flag::Raised;
            false
        }
    });
    if err_seen == Flag::Raised {
        return Err(WalkError::Library);
    }
    if let Some(tail) = idx_slot.owners_by_start.get(pos..) {
        for &idx_u32 in tail {
            let idx = usize::try_from(idx_u32).ok().ok_or(WalkError::Library)?;
            let entry = idx_slot
                .owners
                .get(idx)
                .copied()
                .ok_or(WalkError::Library)?;
            if entry.start != owner_start {
                break;
            }
            if entry.node == owner_node {
                return Ok(OwnerLookup::Found(entry));
            }
        }
    }
    Ok(OwnerLookup::Absent)
}

impl<Node> EdgeShardList<Node> {
    /// Insert `shard_ref` into sorted disjoint `shards`, removing any smaller shards enclosed by it.
    pub(in super::super) fn register(&mut self, shard_ref: ShardRef<Node>)
    where
        Node: Copy,
    {
        if self
            .shards
            .last()
            .is_none_or(|last| last.span.end.0 <= shard_ref.span.start.0)
        {
            self.shards.push(shard_ref);
            return;
        }
        self.shards
            .retain(|existing| span_covers(shard_ref.span, existing.span) == Flag::Lowered);
        if self.shards.capacity() > SCRATCH_RETAIN_CAP {
            self.shards.shrink_to(SCRATCH_RETAIN_CAP);
        }
        let pos = self
            .shards
            .partition_point(|existing| existing.span.start.0 < shard_ref.span.start.0);
        self.shards.insert(pos, shard_ref);
    }
}

/// Borrowed flat-CSR bucket sealer operating on a `DescKeyCache`.
pub(super) struct DescBucketSealer<'a, Node> {
    /// Target descendant key cache whose build postings are sealed into flat CSR arrays.
    pub(super) cache: &'a mut DescKeyCache<Node>,
}

impl<Node> DescBucketSealer<'_, Node> {
    /// Seal multi-entry buckets built in `heads_base..` and `links_base..` into flat CSR arrays in `slots[dslot]`.
    pub(super) fn seal_desc_buckets(
        &mut self,
        dslot: usize,
        heads_base: usize,
        links_base: usize,
    ) -> Result<(), WalkError> {
        let heads_end = self.cache.build_multi_heads.len();
        if heads_base >= heads_end {
            return Ok(());
        }
        let idx_slot = self.cache.slots.get_mut(dslot).ok_or(WalkError::Library)?;
        let mut running = 0_u32;
        let heads_slice = self
            .cache
            .build_multi_heads
            .get_mut(heads_base..heads_end)
            .ok_or(WalkError::Library)?;
        for head in heads_slice.iter_mut() {
            head.write_pos = running;
            head.written = 0;
            head.prev_start = 0;
            head.non_monotonic = Flag::Lowered;
            head.by_start_ord = NO_BY_START;
            let entry = idx_slot
                .buckets
                .get_mut(&head.key)
                .ok_or(WalkError::Library)?;
            *entry = DescBucketRef::Span {
                start: running,
                len: head.len,
                by_start_off: NO_BY_START,
            };
            running = running.checked_add(head.len).ok_or(WalkError::Library)?;
        }
        let total_multi = usize::try_from(running).ok().ok_or(WalkError::Library)?;
        idx_slot.bucket_preorder.resize(total_multi, Count(0));
        let mut any_non_mono = Flag::Lowered;
        let links_end = self.cache.build_links.len();
        let links_slice = self
            .cache
            .build_links
            .get(links_base..links_end)
            .ok_or(WalkError::Library)?;
        for link in links_slice {
            let head_usize = usize::try_from(link.head_idx)
                .ok()
                .ok_or(WalkError::Library)?;
            let head = self
                .cache
                .build_multi_heads
                .get_mut(head_usize)
                .ok_or(WalkError::Library)?;
            let cand_usize = usize::try_from(link.cand_idx)
                .ok()
                .ok_or(WalkError::Library)?;
            let cand_start = idx_slot
                .cands
                .get(cand_usize)
                .ok_or(WalkError::Library)?
                .start;
            let pos = usize::try_from(head.write_pos)
                .ok()
                .ok_or(WalkError::Library)?;
            let dst = idx_slot
                .bucket_preorder
                .get_mut(pos)
                .ok_or(WalkError::Library)?;
            *dst = Count(cand_usize);
            if head.written > 0 && cand_start < head.prev_start {
                head.non_monotonic = Flag::Raised;
                any_non_mono = Flag::Raised;
            }
            head.prev_start = cand_start;
            head.write_pos = head.write_pos.checked_add(1).ok_or(WalkError::Library)?;
            head.written = head.written.checked_add(1).ok_or(WalkError::Library)?;
        }
        if any_non_mono == Flag::Lowered {
            return Ok(());
        }
        self.seal_non_monotonic_by_start(dslot, heads_base, links_base)
    }

    /// Populate flat CSR `bucket_by_start` for any non-monotonic buckets via a single batch sort.
    fn seal_non_monotonic_by_start(
        &mut self,
        dslot: usize,
        heads_base: usize,
        links_base: usize,
    ) -> Result<(), WalkError> {
        let heads_end = self.cache.build_multi_heads.len();
        let links_end = self.cache.build_links.len();
        let idx_slot = self.cache.slots.get_mut(dslot).ok_or(WalkError::Library)?;
        let mut next_ord = 0_u32;
        let mut by_start_running = 0_u32;
        let heads_slice = self
            .cache
            .build_multi_heads
            .get_mut(heads_base..heads_end)
            .ok_or(WalkError::Library)?;
        for head in heads_slice.iter_mut() {
            if head.non_monotonic == Flag::Lowered {
                continue;
            }
            head.by_start_ord = next_ord;
            next_ord = next_ord.checked_add(1).ok_or(WalkError::Library)?;
            let entry = idx_slot
                .buckets
                .get_mut(&head.key)
                .ok_or(WalkError::Library)?;
            if let DescBucketRef::Span { start, len, .. } = *entry {
                *entry = DescBucketRef::Span {
                    start,
                    len,
                    by_start_off: by_start_running,
                };
            }
            by_start_running = by_start_running
                .checked_add(head.len)
                .ok_or(WalkError::Library)?;
        }
        let total_by_start = usize::try_from(by_start_running)
            .ok()
            .ok_or(WalkError::Library)?;
        self.cache.build_by_start_scratch.clear();
        if self.cache.build_by_start_scratch.capacity() > SCRATCH_RETAIN_CAP {
            self.cache
                .build_by_start_scratch
                .shrink_to(SCRATCH_RETAIN_CAP);
        }
        self.cache.build_by_start_scratch.reserve(total_by_start);
        let links_slice = self
            .cache
            .build_links
            .get(links_base..links_end)
            .ok_or(WalkError::Library)?;
        for link in links_slice {
            let head_usize = usize::try_from(link.head_idx)
                .ok()
                .ok_or(WalkError::Library)?;
            let head = self
                .cache
                .build_multi_heads
                .get(head_usize)
                .ok_or(WalkError::Library)?;
            if head.by_start_ord == NO_BY_START {
                continue;
            }
            let cand_usize = usize::try_from(link.cand_idx)
                .ok()
                .ok_or(WalkError::Library)?;
            let cand_start = idx_slot
                .cands
                .get(cand_usize)
                .ok_or(WalkError::Library)?
                .start;
            self.cache.build_by_start_scratch.push((
                head.by_start_ord,
                cand_start,
                Count(cand_usize),
            ));
        }
        self.cache
            .build_by_start_scratch
            .sort_unstable_by_key(|&(ord, start, cand_idx)| (ord, start, cand_idx.0));
        idx_slot
            .bucket_by_start
            .reserve(self.cache.build_by_start_scratch.len());
        idx_slot.bucket_by_start.extend(
            self.cache
                .build_by_start_scratch
                .iter()
                .map(|&(_, _, idx)| idx),
        );
        self.cache.build_by_start_scratch.clear();
        if self.cache.build_by_start_scratch.capacity() > SCRATCH_RETAIN_CAP {
            self.cache
                .build_by_start_scratch
                .shrink_to(SCRATCH_RETAIN_CAP);
        }
        Ok(())
    }
}
