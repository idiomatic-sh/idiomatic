//! Structural shard/owner lookup helpers and flat CSR + Merge-Sort Tree bucket sealing for `descendant_keyed.rs`.

use super::super::super::types::{
    DescBucketRef, DescKeyCache, DescKeyIndex, EdgeShardList, FirstShardEntry, NO_MST_OFFSET,
    NO_OWNER_IDX, OwnerInterval, OwnerKey, RootNode, ShardEntry,
};
use crate::direct_walk::schema::AncestorFrame;
use rustc_hash::FxHashMap;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_tree::schema::NodeFacts;
use ryo_language::{ByteSpan, Count, Flag};
use std::collections::BTreeMap;

/// Outcome of indexing into the combined `[base_ancestors..., extra_ancestors...]` stack.
#[derive(Clone, Copy)]
pub(in super::super) enum AncAt<Node> {
    /// Requested depth is out of bounds.
    Absent,
    /// Ancestor frame at the requested depth.
    Frame(AncestorFrame<Node>),
}

/// Outcome of locating a nested `owner_node` inside a shard's `owners` table.
pub(in super::super) enum OwnerLookup<Node> {
    /// Matching recorded interior owner interval found.
    Found(OwnerInterval<Node>),
    /// Owner was not recorded (meaning zero matching candidates inside its subtree).
    Absent,
}

/// Outcome of locating an active shard entry by root node in `EdgeShardList`.
#[derive(Clone, Copy)]
pub(in super::super) enum EntryFound {
    /// No active shard entry matches the requested root node.
    Absent,
    /// Matching active entry index inside `EdgeShardList::entries`.
    At(u32),
}

/// Read the ancestor frame at exact tree `depth` across `[base_ancestors..., extra_ancestors...]` in O(1).
#[inline]
pub(in super::super) fn ancestor_at<Node>(
    base_ancestors: &[AncestorFrame<Node>],
    extra_ancestors: &[AncestorFrame<Node>],
    depth: usize,
) -> AncAt<Node>
where
    Node: Copy,
{
    if let Some(&frame) = base_ancestors.get(depth) {
        AncAt::Frame(frame)
    } else if let Some(extra_idx) = depth.checked_sub(base_ancestors.len())
        && let Some(&frame) = extra_ancestors.get(extra_idx)
    {
        AncAt::Frame(frame)
    } else {
        AncAt::Absent
    }
}

/// Return `Flag::Raised` if `outer` byte-contains `inner` (advisory heuristic for upward escalation only).
#[inline]
pub(in super::super) const fn span_covers(outer: ByteSpan, inner: ByteSpan) -> Flag {
    if outer.start.0 <= inner.start.0 && inner.end.0 <= outer.end.0 {
        Flag::Raised
    } else {
        Flag::Lowered
    }
}

/// Return the number of bottom-up Merge-Sort Tree levels (including implicit level 0) for `len`.
#[inline]
pub(in super::super) const fn mst_levels(len: usize) -> usize {
    if len <= 1 {
        return 1_usize;
    }
    let mut levels = 1_usize;
    let mut width = 1_usize;
    while width < len {
        width <<= 1_u32;
        levels += 1;
    }
    levels
}

/// Locate `owner_node` inside `idx_slot.owners` in O(1) via `OwnerKey` hash lookup + exact `Node` verification.
pub(in super::super) fn lookup_owner_in_slot<Node>(
    idx_slot: &DescKeyIndex<Node>,
    owner_node: Node,
    owner_facts: NodeFacts,
    owner_depth: u32,
) -> Result<(OwnerLookup<Node>, u64), WalkError>
where
    Node: Copy + PartialEq,
{
    let key = OwnerKey {
        start: owner_facts.span.start,
        end: owner_facts.span.end,
        kind: owner_facts.kind,
        depth: owner_depth,
    };
    let mut steps = 1_u64;
    if idx_slot.owners.len() <= 1 {
        return Ok((OwnerLookup::Absent, steps));
    }
    let Some(&head) = idx_slot.owner_lookup.get(&key) else {
        return Ok((OwnerLookup::Absent, steps));
    };
    let mut cur = head;
    while cur != NO_OWNER_IDX {
        steps = steps.saturating_add(1);
        let idx = usize::try_from(cur).ok().ok_or(WalkError::Library)?;
        let entry = idx_slot
            .owners
            .get(idx)
            .copied()
            .ok_or(WalkError::Library)?;
        if entry.node == owner_node {
            return Ok((OwnerLookup::Found(entry), steps));
        }
        cur = entry.next_same_key;
    }
    Ok((OwnerLookup::Absent, steps))
}

impl<Node> EdgeShardList<Node> {
    /// Construct an empty structural shard registry for one `(EdgeId, StopScopeKey)`.
    pub(in super::super) fn empty() -> Self {
        Self {
            first: FirstShardEntry::Empty,
            entries: Vec::new(),
            root_to_entry: FxHashMap::default(),
            depth_counts: BTreeMap::new(),
            last_hit_entry: NO_OWNER_IDX,
            last_built_entry: NO_OWNER_IDX,
            active_count: 0,
        }
    }

    /// Read the registered shard entry at logical index `entry_idx` in O(1).
    #[inline]
    pub(in super::super) fn entry_at(&self, entry_idx: u32) -> Result<ShardEntry<Node>, WalkError>
    where
        Node: Copy,
    {
        match self.first {
            FirstShardEntry::Empty => Err(WalkError::Library),
            FirstShardEntry::Inline { entry, .. } => {
                if entry_idx == 0 {
                    Ok(entry)
                } else {
                    Err(WalkError::Library)
                }
            }
            FirstShardEntry::Spilled => {
                let idx = usize::try_from(entry_idx).ok().ok_or(WalkError::Library)?;
                self.entries.get(idx).copied().ok_or(WalkError::Library)
            }
        }
    }

    /// Look up an active shard entry matching `(key, root_node)` in O(1), returning `(EntryFound, steps)`.
    pub(in super::super) fn find_active_entry(
        &self,
        key: OwnerKey,
        root_node: Node,
    ) -> Result<(EntryFound, u64), WalkError>
    where
        Node: Copy + PartialEq,
    {
        let mut steps = 1_u64;
        match self.first {
            FirstShardEntry::Empty => return Ok((EntryFound::Absent, steps)),
            FirstShardEntry::Inline {
                key: first_key,
                entry,
            } => {
                if entry.active == Flag::Raised && first_key == key && entry.root_node == root_node
                {
                    return Ok((EntryFound::At(0), steps));
                }
                return Ok((EntryFound::Absent, steps));
            }
            FirstShardEntry::Spilled => {}
        }
        let Some(&head) = self.root_to_entry.get(&key) else {
            return Ok((EntryFound::Absent, steps));
        };
        let mut cur = head;
        while cur != NO_OWNER_IDX {
            steps = steps.saturating_add(1);
            let idx = usize::try_from(cur).ok().ok_or(WalkError::Library)?;
            let entry = self.entries.get(idx).copied().ok_or(WalkError::Library)?;
            if entry.active == Flag::Raised && entry.root_node == root_node {
                return Ok((EntryFound::At(cur), steps));
            }
            cur = entry.next_same_key;
        }
        Ok((EntryFound::Absent, steps))
    }

    /// Register a new active shard entry in O(1) amortized (zero heap alloc for the first entry).
    pub(in super::super) fn register_entry(
        &mut self,
        key: OwnerKey,
        root_node: Node,
        root_span: ByteSpan,
        parent_node: RootNode<Node>,
        slot_idx: u32,
        expansion_exp: u8,
    ) -> Result<u32, WalkError>
    where
        Node: Copy,
    {
        match self.first {
            FirstShardEntry::Empty => {
                self.first = FirstShardEntry::Inline {
                    key,
                    entry: ShardEntry {
                        root_node,
                        root_span,
                        root_depth: key.depth,
                        parent_node,
                        slot_idx,
                        expansion_exp,
                        next_same_key: NO_OWNER_IDX,
                        active: Flag::Raised,
                    },
                };
                self.active_count = 1;
                self.last_hit_entry = 0;
                self.last_built_entry = 0;
                return Ok(0);
            }
            FirstShardEntry::Inline {
                key: first_key,
                entry: first_entry,
            } => {
                self.entries.clear();
                self.entries.push(first_entry);
                self.root_to_entry.extend([(first_key, 0_u32)]);
                if first_entry.active == Flag::Raised {
                    let depth_slot = self.depth_counts.entry(first_key.depth).or_insert(0);
                    *depth_slot = depth_slot.checked_add(1).ok_or(WalkError::Library)?;
                }
                self.first = FirstShardEntry::Spilled;
            }
            FirstShardEntry::Spilled => {}
        }
        let entry_idx = u32::try_from(self.entries.len())
            .ok()
            .ok_or(WalkError::Library)?;
        if entry_idx == NO_OWNER_IDX {
            return Err(WalkError::Library);
        }
        let prev_head = match self.root_to_entry.get(&key) {
            Some(&head) => head,
            None => NO_OWNER_IDX,
        };
        self.entries.push(ShardEntry {
            root_node,
            root_span,
            root_depth: key.depth,
            parent_node,
            slot_idx,
            expansion_exp,
            next_same_key: prev_head,
            active: Flag::Raised,
        });
        self.root_to_entry.extend([(key, entry_idx)]);
        let depth_slot = self.depth_counts.entry(key.depth).or_insert(0);
        *depth_slot = depth_slot.checked_add(1).ok_or(WalkError::Library)?;
        self.active_count = self.active_count.checked_add(1).ok_or(WalkError::Library)?;
        self.last_hit_entry = entry_idx;
        self.last_built_entry = entry_idx;
        Ok(entry_idx)
    }

    /// Deactivate a superseded shard entry in O(1), updating depth counts and cached entry pointers.
    pub(in super::super) fn deactivate_entry(&mut self, entry_idx: u32) -> Result<u32, WalkError> {
        match &mut self.first {
            FirstShardEntry::Empty => return Err(WalkError::Library),
            FirstShardEntry::Inline { entry, .. } => {
                if entry_idx != 0 || entry.active == Flag::Lowered {
                    return Err(WalkError::Library);
                }
                entry.active = Flag::Lowered;
                let slot_idx = entry.slot_idx;
                self.active_count = self.active_count.checked_sub(1).ok_or(WalkError::Library)?;
                if self.last_hit_entry == 0 {
                    self.last_hit_entry = NO_OWNER_IDX;
                }
                if self.last_built_entry == 0 {
                    self.last_built_entry = NO_OWNER_IDX;
                }
                return Ok(slot_idx);
            }
            FirstShardEntry::Spilled => {}
        }
        let idx = usize::try_from(entry_idx).ok().ok_or(WalkError::Library)?;
        let entry = self.entries.get_mut(idx).ok_or(WalkError::Library)?;
        if entry.active == Flag::Lowered {
            return Err(WalkError::Library);
        }
        entry.active = Flag::Lowered;
        let depth = entry.root_depth;
        let slot_idx = entry.slot_idx;
        let remove_depth = {
            let count = self
                .depth_counts
                .get_mut(&depth)
                .ok_or(WalkError::Library)?;
            *count = count.checked_sub(1).ok_or(WalkError::Library)?;
            *count == 0
        };
        if remove_depth && self.depth_counts.remove(&depth).is_some() {
            // Removed exhausted depth bucket.
        }
        self.active_count = self.active_count.checked_sub(1).ok_or(WalkError::Library)?;
        if self.last_hit_entry == entry_idx {
            self.last_hit_entry = NO_OWNER_IDX;
        }
        if self.last_built_entry == entry_idx {
            self.last_built_entry = NO_OWNER_IDX;
        }
        Ok(slot_idx)
    }
}

/// Borrowed flat-CSR + Merge-Sort Tree bucket sealer operating on `cache.slots[dslot]`.
pub(super) struct DescBucketSealer<'a, Node> {
    /// Target descendant key cache whose build postings are sealed into flat CSR arrays.
    pub(super) cache: &'a mut DescKeyCache<Node>,
    /// Target shard slot index in `cache.slots`.
    pub(super) dslot: usize,
    /// Base offset in `cache.build_multi_heads` for this sweep.
    pub(super) heads_base: usize,
}

impl<Node> DescBucketSealer<'_, Node> {
    /// Seal multi-entry buckets built in `heads_base..` and `links_base..` into flat CSR arrays in `slots[dslot]`.
    pub(super) fn seal_desc_buckets(&mut self, links_base: usize) -> Result<(), WalkError> {
        let heads_end = self.cache.build_multi_heads.len();
        if self.heads_base >= heads_end {
            return Ok(());
        }
        let idx_slot = self
            .cache
            .slots
            .get_mut(self.dslot)
            .ok_or(WalkError::Library)?;
        let mut running = 0_u32;
        let heads_slice = self
            .cache
            .build_multi_heads
            .get_mut(self.heads_base..heads_end)
            .ok_or(WalkError::Library)?;
        for head in heads_slice.iter_mut() {
            head.write_pos = running;
            head.written = 0;
            head.prev_start = 0;
            head.non_monotonic = Flag::Lowered;
            let entry = idx_slot
                .buckets
                .get_mut(&head.key)
                .ok_or(WalkError::Library)?;
            *entry = DescBucketRef::Span {
                start: running,
                len: head.len,
                mst_off: NO_MST_OFFSET,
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
        self.reserve_mst_storage(heads_end)?;
        for head_idx in self.heads_base..heads_end {
            self.seal_one_bucket_mst(head_idx)?;
        }
        Ok(())
    }

    /// Pre-reserve flat MST storage across all non-monotonic heads in `heads_base..heads_end`.
    fn reserve_mst_storage(&mut self, heads_end: usize) -> Result<(), WalkError> {
        let heads_slice = self
            .cache
            .build_multi_heads
            .get(self.heads_base..heads_end)
            .ok_or(WalkError::Library)?;
        let mut total_mst_u32s = 0_usize;
        for head in heads_slice {
            if head.non_monotonic == Flag::Lowered {
                continue;
            }
            let len = usize::try_from(head.len).ok().ok_or(WalkError::Library)?;
            let stored_levels = mst_levels(len).saturating_sub(1);
            let needed = stored_levels.checked_mul(len).ok_or(WalkError::Library)?;
            total_mst_u32s = total_mst_u32s
                .checked_add(needed)
                .ok_or(WalkError::Library)?;
        }
        let idx_slot = self
            .cache
            .slots
            .get_mut(self.dslot)
            .ok_or(WalkError::Library)?;
        idx_slot.bucket_mst_starts.reserve(total_mst_u32s);
        Ok(())
    }

    /// Build bottom-up Merge-Sort Tree levels `1..levels` for one non-monotonic bucket head.
    fn seal_one_bucket_mst(&mut self, head_idx: usize) -> Result<(), WalkError> {
        let (key, head_len, non_mono) = {
            let head = self
                .cache
                .build_multi_heads
                .get(head_idx)
                .ok_or(WalkError::Library)?;
            (head.key, head.len, head.non_monotonic)
        };
        if non_mono == Flag::Lowered {
            return Ok(());
        }
        let len = usize::try_from(head_len).ok().ok_or(WalkError::Library)?;
        let levels = mst_levels(len);
        if levels <= 1 {
            return Ok(());
        }
        let mst_base = {
            let idx_slot = self
                .cache
                .slots
                .get_mut(self.dslot)
                .ok_or(WalkError::Library)?;
            let mst_off = u32::try_from(idx_slot.bucket_mst_starts.len())
                .ok()
                .ok_or(WalkError::Library)?;
            if mst_off == NO_MST_OFFSET {
                return Err(WalkError::Library);
            }
            let pre_start = {
                let entry = idx_slot.buckets.get_mut(&key).ok_or(WalkError::Library)?;
                let DescBucketRef::Span { start, .. } = *entry else {
                    return Err(WalkError::Library);
                };
                *entry = DescBucketRef::Span {
                    start,
                    len: head_len,
                    mst_off,
                };
                usize::try_from(start).ok().ok_or(WalkError::Library)?
            };
            let pre_hi = pre_start.checked_add(len).ok_or(WalkError::Library)?;
            let preorder = idx_slot
                .bucket_preorder
                .get(pre_start..pre_hi)
                .ok_or(WalkError::Library)?;
            let cands = idx_slot.cands.as_slice();
            for pair in preorder.chunks(2) {
                let c0 = pair.first().ok_or(WalkError::Library)?.0;
                let s0 = cands.get(c0).ok_or(WalkError::Library)?.start;
                if let Some(second) = pair.get(1) {
                    let s1 = cands.get(second.0).ok_or(WalkError::Library)?.start;
                    if s0 <= s1 {
                        idx_slot.bucket_mst_starts.push(s0);
                        idx_slot.bucket_mst_starts.push(s1);
                    } else {
                        idx_slot.bucket_mst_starts.push(s1);
                        idx_slot.bucket_mst_starts.push(s0);
                    }
                } else {
                    idx_slot.bucket_mst_starts.push(s0);
                }
            }
            usize::try_from(mst_off).ok().ok_or(WalkError::Library)?
        };
        for lvl in 2..levels {
            self.merge_mst_level(mst_base, len, lvl)?;
        }
        Ok(())
    }

    /// Merge all adjacent sorted runs of level `lvl - 1` into level `lvl` in one flat O(`len`) pass.
    fn merge_mst_level(
        &mut self,
        mst_base: usize,
        len: usize,
        lvl: usize,
    ) -> Result<(), WalkError> {
        let prev_off = mst_base
            .checked_add((lvl - 2).checked_mul(len).ok_or(WalkError::Library)?)
            .ok_or(WalkError::Library)?;
        let prev_end = prev_off.checked_add(len).ok_or(WalkError::Library)?;
        let half = 1_usize << (lvl - 1);
        let full = 1_usize << lvl;
        let mst = &mut self
            .cache
            .slots
            .get_mut(self.dslot)
            .ok_or(WalkError::Library)?
            .bucket_mst_starts;
        let mut block = 0_usize;
        let mut li = prev_off;
        let mut mid_idx = prev_off
            .checked_add(half.min(len))
            .ok_or(WalkError::Library)?;
        let mut ri = mid_idx;
        let mut r_end = prev_off
            .checked_add(full.min(len))
            .ok_or(WalkError::Library)?;
        for _ in 0..len {
            if li == mid_idx && ri == r_end {
                block = block.saturating_add(full);
                let next_mid = block.saturating_add(half).min(len);
                let next_hi = block.saturating_add(full).min(len);
                li = prev_off.checked_add(block).ok_or(WalkError::Library)?;
                mid_idx = prev_off.checked_add(next_mid).ok_or(WalkError::Library)?;
                ri = mid_idx;
                r_end = prev_off.checked_add(next_hi).ok_or(WalkError::Library)?;
            }
            if r_end > prev_end {
                return Err(WalkError::Library);
            }
            let take_left = if li < mid_idx && ri < r_end {
                let lv = *mst.get(li).ok_or(WalkError::Library)?;
                let rv = *mst.get(ri).ok_or(WalkError::Library)?;
                lv <= rv
            } else {
                li < mid_idx
            };
            let val = if take_left {
                let lv = *mst.get(li).ok_or(WalkError::Library)?;
                li += 1;
                lv
            } else {
                let rv = *mst.get(ri).ok_or(WalkError::Library)?;
                ri += 1;
                rv
            };
            mst.push(val);
        }
        Ok(())
    }
}
