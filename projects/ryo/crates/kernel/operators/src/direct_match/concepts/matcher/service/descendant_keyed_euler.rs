//! Structural shard/owner lookup helpers and flat CSR + Merge-Sort Tree bucket sealing.

use super::super::constants::SCRATCH_RETAIN_CAP;
use super::super::schema::{
    DescBucketRef, ExpansionExp, FirstShardEntry, MstOffset, NO_MST_OFFSET, NO_OWNER_IDX, OwnerIdx,
    OwnerKey, RootNode, ShardCount, ShardEntry, ShardSlotIdx, SpanPos, TreeDepth, WorkSteps,
};
use super::super::types::{DescKeyCache, DescKeyIndex, EdgeShardList};
use super::{AncAt, EntryFound, EntryFoundSteps, OwnerLookup, OwnerLookupSteps};
use crate::direct_walk::schema::AncestorFrame;
use rustc_hash::{FxBuildHasher, FxHashMap};
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_tree::schema::NodeFacts;
use ryo_language::{ByteSpan, Count, Flag, Offset};
use std::collections::BTreeMap;

/// Construct an empty structural shard registry for one `(EdgeId, StopScopeKey)`.
pub(super) fn empty_edge_shard_list<Node>() -> EdgeShardList<Node> {
    EdgeShardList {
        first: FirstShardEntry::Empty,
        entries: Vec::new(),
        root_to_entry: FxHashMap::with_hasher(FxBuildHasher),
        depth_counts: BTreeMap::new(),
        last_hit_entry: NO_OWNER_IDX,
        last_built_entry: NO_OWNER_IDX,
        active_count: ShardCount(0),
    }
}

/// Read the ancestor frame at exact tree `depth` across `[base_ancestors..., extra_ancestors...]` in O(1).
#[inline]
pub(super) fn ancestor_at<Node>(
    base_ancestors: &[AncestorFrame<Node>],
    extra_ancestors: &[AncestorFrame<Node>],
    depth: Count,
) -> AncAt<Node>
where
    Node: Copy,
{
    if let Some(&frame) = base_ancestors.get(depth.0) {
        AncAt::Frame(frame)
    } else if let Some(extra_idx) = depth.0.checked_sub(base_ancestors.len())
        && let Some(&frame) = extra_ancestors.get(extra_idx)
    {
        AncAt::Frame(frame)
    } else {
        AncAt::Absent
    }
}

/// Return `Flag::Raised` if `outer` byte-contains `inner` (advisory heuristic for upward escalation only).
#[inline]
pub(super) const fn span_covers(outer: ByteSpan, inner: ByteSpan) -> Flag {
    if outer.start.0 <= inner.start.0 && inner.end.0 <= outer.end.0 {
        Flag::Raised
    } else {
        Flag::Lowered
    }
}

/// Return the number of bottom-up Merge-Sort Tree levels (including implicit level 0) for `len`.
#[inline]
pub(super) const fn mst_levels(len: Count) -> Count {
    if len.0 <= 1 {
        return Count(1);
    }
    let mut levels = 1_usize;
    let mut width = 1_usize;
    while width < len.0 {
        width <<= 1_u32;
        levels += 1;
    }
    Count(levels)
}

/// Locate `owner_node` inside `idx_slot.owners` in O(1) via `OwnerKey` hash lookup + exact `Node` verification.
pub(super) fn lookup_owner_in_slot<Node>(
    idx_slot: &DescKeyIndex<Node>,
    owner_node: Node,
    owner_facts: NodeFacts,
    owner_depth: TreeDepth,
) -> Result<OwnerLookupSteps<Node>, WalkError>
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
        return Ok(OwnerLookupSteps {
            found: OwnerLookup::Absent,
            steps: WorkSteps(steps),
        });
    }
    let Some(&head) = idx_slot.owner_lookup.get(&key) else {
        return Ok(OwnerLookupSteps {
            found: OwnerLookup::Absent,
            steps: WorkSteps(steps),
        });
    };
    let mut cur = head;
    while cur != NO_OWNER_IDX {
        steps = steps.saturating_add(1);
        let Ok(idx) = usize::try_from(cur.0) else {
            return Err(WalkError::Library);
        };
        let entry = idx_slot
            .owners
            .get(idx)
            .copied()
            .ok_or(WalkError::Library)?;
        if entry.node == owner_node {
            return Ok(OwnerLookupSteps {
                found: OwnerLookup::Found(entry),
                steps: WorkSteps(steps),
            });
        }
        cur = entry.next_same_key;
    }
    Ok(OwnerLookupSteps {
        found: OwnerLookup::Absent,
        steps: WorkSteps(steps),
    })
}

impl<Node> EdgeShardList<Node> {
    /// Read the registered shard entry at logical index `entry_idx` in O(1).
    #[inline]
    pub(super) fn entry_at(&self, entry_idx: OwnerIdx) -> Result<ShardEntry<Node>, WalkError>
    where
        Node: Copy,
    {
        match self.first {
            FirstShardEntry::Empty => Err(WalkError::Library),
            FirstShardEntry::Inline { entry, .. } => {
                if entry_idx == OwnerIdx(0) {
                    Ok(entry)
                } else {
                    Err(WalkError::Library)
                }
            }
            FirstShardEntry::Spilled => {
                let Ok(idx) = usize::try_from(entry_idx.0) else {
                    return Err(WalkError::Library);
                };
                self.entries.get(idx).copied().ok_or(WalkError::Library)
            }
        }
    }

    /// Look up an active shard entry matching `(key, root_node)` in O(1).
    pub(super) fn find_active_entry(
        &self,
        key: OwnerKey,
        root_node: Node,
    ) -> Result<EntryFoundSteps, WalkError>
    where
        Node: Copy + PartialEq,
    {
        let mut steps = 1_u64;
        match self.first {
            FirstShardEntry::Empty => {
                return Ok(EntryFoundSteps {
                    found: EntryFound::Absent,
                    steps: WorkSteps(steps),
                });
            }
            FirstShardEntry::Inline {
                key: first_key,
                entry,
            } => {
                if entry.active == Flag::Raised && first_key == key && entry.root_node == root_node
                {
                    return Ok(EntryFoundSteps {
                        found: EntryFound::At(OwnerIdx(0)),
                        steps: WorkSteps(steps),
                    });
                }
                return Ok(EntryFoundSteps {
                    found: EntryFound::Absent,
                    steps: WorkSteps(steps),
                });
            }
            FirstShardEntry::Spilled => {}
        }
        let Some(&head) = self.root_to_entry.get(&key) else {
            return Ok(EntryFoundSteps {
                found: EntryFound::Absent,
                steps: WorkSteps(steps),
            });
        };
        let mut cur = head;
        while cur != NO_OWNER_IDX {
            steps = steps.saturating_add(1);
            let Ok(idx) = usize::try_from(cur.0) else {
                return Err(WalkError::Library);
            };
            let entry = self.entries.get(idx).copied().ok_or(WalkError::Library)?;
            if entry.active == Flag::Raised && entry.root_node == root_node {
                return Ok(EntryFoundSteps {
                    found: EntryFound::At(cur),
                    steps: WorkSteps(steps),
                });
            }
            cur = entry.next_same_key;
        }
        Ok(EntryFoundSteps {
            found: EntryFound::Absent,
            steps: WorkSteps(steps),
        })
    }

    /// Register a new active shard entry in O(1) amortized (zero heap alloc for the first entry).
    pub(super) fn register_entry(
        &mut self,
        key: OwnerKey,
        root_node: Node,
        root_span: ByteSpan,
        parent_node: RootNode<Node>,
        slot_idx: ShardSlotIdx,
        expansion_exp: ExpansionExp,
    ) -> Result<OwnerIdx, WalkError>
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
                self.active_count = ShardCount(1);
                self.last_hit_entry = OwnerIdx(0);
                self.last_built_entry = OwnerIdx(0);
                return Ok(OwnerIdx(0));
            }
            FirstShardEntry::Inline {
                key: first_key,
                entry: first_entry,
            } => {
                self.entries.clear();
                if self.entries.capacity() > SCRATCH_RETAIN_CAP {
                    self.entries.shrink_to(SCRATCH_RETAIN_CAP);
                }
                self.entries.push(first_entry);
                self.root_to_entry.extend([(first_key, OwnerIdx(0))]);
                if first_entry.active == Flag::Raised {
                    let depth_slot = self
                        .depth_counts
                        .entry(first_key.depth)
                        .or_insert(ShardCount(0));
                    depth_slot.0 = depth_slot.0.checked_add(1).ok_or(WalkError::Library)?;
                }
                self.first = FirstShardEntry::Spilled;
            }
            FirstShardEntry::Spilled => {}
        }
        let Ok(entry_raw) = u32::try_from(self.entries.len()) else {
            return Err(WalkError::Library);
        };
        let entry_idx = OwnerIdx(entry_raw);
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
        let depth_slot = self.depth_counts.entry(key.depth).or_insert(ShardCount(0));
        depth_slot.0 = depth_slot.0.checked_add(1).ok_or(WalkError::Library)?;
        self.active_count = ShardCount(
            self.active_count
                .0
                .checked_add(1)
                .ok_or(WalkError::Library)?,
        );
        self.last_hit_entry = entry_idx;
        self.last_built_entry = entry_idx;
        Ok(entry_idx)
    }

    /// Deactivate a superseded shard entry in O(1), updating depth counts and cached entry pointers.
    pub(super) fn deactivate_entry(
        &mut self,
        entry_idx: OwnerIdx,
    ) -> Result<ShardSlotIdx, WalkError> {
        match &mut self.first {
            FirstShardEntry::Empty => return Err(WalkError::Library),
            FirstShardEntry::Inline { entry, .. } => {
                if entry_idx != OwnerIdx(0) || entry.active == Flag::Lowered {
                    return Err(WalkError::Library);
                }
                entry.active = Flag::Lowered;
                let slot_idx = entry.slot_idx;
                self.active_count = ShardCount(
                    self.active_count
                        .0
                        .checked_sub(1)
                        .ok_or(WalkError::Library)?,
                );
                if self.last_hit_entry == OwnerIdx(0) {
                    self.last_hit_entry = NO_OWNER_IDX;
                }
                if self.last_built_entry == OwnerIdx(0) {
                    self.last_built_entry = NO_OWNER_IDX;
                }
                return Ok(slot_idx);
            }
            FirstShardEntry::Spilled => {}
        }
        let Ok(idx) = usize::try_from(entry_idx.0) else {
            return Err(WalkError::Library);
        };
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
            count.0 = count.0.checked_sub(1).ok_or(WalkError::Library)?;
            count.0 == 0
        };
        if remove_depth && self.depth_counts.remove(&depth).is_some() {
            // Removed exhausted depth bucket.
        }
        self.active_count = ShardCount(
            self.active_count
                .0
                .checked_sub(1)
                .ok_or(WalkError::Library)?,
        );
        if self.last_hit_entry == entry_idx {
            self.last_hit_entry = NO_OWNER_IDX;
        }
        if self.last_built_entry == entry_idx {
            self.last_built_entry = NO_OWNER_IDX;
        }
        Ok(slot_idx)
    }
}

impl<Node> DescKeyCache<Node> {
    /// Seal multi-entry buckets built in `heads_base..` and `links_base..` into flat CSR arrays in `slots[dslot]`.
    pub(super) fn seal_desc_buckets(
        &mut self,
        dslot: Count,
        heads_base: Count,
        links_base: Count,
    ) -> Result<(), WalkError> {
        let heads_end = self.build_multi_heads.len();
        if heads_base.0 >= heads_end {
            return Ok(());
        }
        let idx_slot = self.slots.get_mut(dslot.0).ok_or(WalkError::Library)?;
        let mut running = 0_u32;
        let heads_slice = self
            .build_multi_heads
            .get_mut(heads_base.0..heads_end)
            .ok_or(WalkError::Library)?;
        for head in heads_slice.iter_mut() {
            head.write_pos = SpanPos(running);
            head.written = SpanPos(0);
            head.prev_start = Offset(0);
            head.non_monotonic = Flag::Lowered;
            let entry = idx_slot
                .buckets
                .get_mut(&head.key)
                .ok_or(WalkError::Library)?;
            *entry = DescBucketRef::Span {
                start: SpanPos(running),
                len: head.len,
                mst_off: NO_MST_OFFSET,
            };
            running = running.checked_add(head.len.0).ok_or(WalkError::Library)?;
        }
        let Ok(total_multi) = usize::try_from(running) else {
            return Err(WalkError::Library);
        };
        idx_slot.bucket_preorder.resize(total_multi, Count(0));
        let mut any_non_mono = Flag::Lowered;
        let links_end = self.build_links.len();
        let links_slice = self
            .build_links
            .get(links_base.0..links_end)
            .ok_or(WalkError::Library)?;
        for link in links_slice {
            let Ok(head_usize) = usize::try_from(link.head_idx.0) else {
                return Err(WalkError::Library);
            };
            let head = self
                .build_multi_heads
                .get_mut(head_usize)
                .ok_or(WalkError::Library)?;
            let Ok(cand_usize) = usize::try_from(link.cand_idx.0) else {
                return Err(WalkError::Library);
            };
            let cand_start = idx_slot
                .cands
                .get(cand_usize)
                .ok_or(WalkError::Library)?
                .start;
            let Ok(pos) = usize::try_from(head.write_pos.0) else {
                return Err(WalkError::Library);
            };
            let dst = idx_slot
                .bucket_preorder
                .get_mut(pos)
                .ok_or(WalkError::Library)?;
            *dst = Count(cand_usize);
            if head.written.0 > 0 && cand_start.0 < head.prev_start.0 {
                head.non_monotonic = Flag::Raised;
                any_non_mono = Flag::Raised;
            }
            head.prev_start = cand_start;
            head.write_pos = SpanPos(head.write_pos.0.checked_add(1).ok_or(WalkError::Library)?);
            head.written = SpanPos(head.written.0.checked_add(1).ok_or(WalkError::Library)?);
        }
        if any_non_mono == Flag::Lowered {
            return Ok(());
        }
        self.reserve_mst_storage(dslot, heads_base, Count(heads_end))?;
        for head_idx in heads_base.0..heads_end {
            self.seal_one_bucket_mst(dslot, Count(head_idx))?;
        }
        Ok(())
    }

    /// Pre-reserve flat MST storage across all non-monotonic heads in `heads_base..heads_end`.
    fn reserve_mst_storage(
        &mut self,
        dslot: Count,
        heads_base: Count,
        heads_end: Count,
    ) -> Result<(), WalkError> {
        let heads_slice = self
            .build_multi_heads
            .get(heads_base.0..heads_end.0)
            .ok_or(WalkError::Library)?;
        let mut total_mst = 0_usize;
        for head in heads_slice {
            if head.non_monotonic == Flag::Lowered {
                continue;
            }
            let Ok(len) = usize::try_from(head.len.0) else {
                return Err(WalkError::Library);
            };
            let stored_levels = mst_levels(Count(len)).0.saturating_sub(1);
            let needed = stored_levels.checked_mul(len).ok_or(WalkError::Library)?;
            total_mst = total_mst.checked_add(needed).ok_or(WalkError::Library)?;
        }
        let idx_slot = self.slots.get_mut(dslot.0).ok_or(WalkError::Library)?;
        idx_slot.bucket_mst_starts.reserve(total_mst);
        Ok(())
    }

    /// Build bottom-up Merge-Sort Tree levels `1..levels` for one non-monotonic bucket head.
    fn seal_one_bucket_mst(&mut self, dslot: Count, head_idx: Count) -> Result<(), WalkError> {
        let head = self
            .build_multi_heads
            .get(head_idx.0)
            .copied()
            .ok_or(WalkError::Library)?;
        if head.non_monotonic == Flag::Lowered {
            return Ok(());
        }
        let Ok(len) = usize::try_from(head.len.0) else {
            return Err(WalkError::Library);
        };
        let levels = mst_levels(Count(len));
        if levels.0 <= 1 {
            return Ok(());
        }
        let mst_base = {
            let idx_slot = self.slots.get_mut(dslot.0).ok_or(WalkError::Library)?;
            let Ok(mst_raw) = u32::try_from(idx_slot.bucket_mst_starts.len()) else {
                return Err(WalkError::Library);
            };
            let mst_off = MstOffset(mst_raw);
            if mst_off == NO_MST_OFFSET {
                return Err(WalkError::Library);
            }
            let pre_start = {
                let entry = idx_slot
                    .buckets
                    .get_mut(&head.key)
                    .ok_or(WalkError::Library)?;
                let DescBucketRef::Span { start, .. } = *entry else {
                    return Err(WalkError::Library);
                };
                *entry = DescBucketRef::Span {
                    start,
                    len: head.len,
                    mst_off,
                };
                let Ok(start_usize) = usize::try_from(start.0) else {
                    return Err(WalkError::Library);
                };
                start_usize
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
                    if s0.0 <= s1.0 {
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
            let Ok(base) = usize::try_from(mst_off.0) else {
                return Err(WalkError::Library);
            };
            Count(base)
        };
        for lvl in 2..levels.0 {
            self.merge_mst_level(dslot, mst_base, Count(len), Count(lvl))?;
        }
        Ok(())
    }

    /// Merge all adjacent sorted runs of level `lvl - 1` into level `lvl` in one flat O(`len`) pass.
    fn merge_mst_level(
        &mut self,
        dslot: Count,
        mst_base: Count,
        len: Count,
        lvl: Count,
    ) -> Result<(), WalkError> {
        let prev_off = mst_base
            .0
            .checked_add((lvl.0 - 2).checked_mul(len.0).ok_or(WalkError::Library)?)
            .ok_or(WalkError::Library)?;
        let prev_end = prev_off.checked_add(len.0).ok_or(WalkError::Library)?;
        let half = 1_usize << (lvl.0 - 1);
        let full = 1_usize << lvl.0;
        let mst = &mut self
            .slots
            .get_mut(dslot.0)
            .ok_or(WalkError::Library)?
            .bucket_mst_starts;
        let mut block = 0_usize;
        let mut li = prev_off;
        let mut mid_idx = prev_off
            .checked_add(half.min(len.0))
            .ok_or(WalkError::Library)?;
        let mut ri = mid_idx;
        let mut r_end = prev_off
            .checked_add(full.min(len.0))
            .ok_or(WalkError::Library)?;
        for _ in 0..len.0 {
            if li == mid_idx && ri == r_end {
                block = block.saturating_add(full);
                let next_mid = block.saturating_add(half).min(len.0);
                let next_hi = block.saturating_add(full).min(len.0);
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
                lv.0 <= rv.0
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
