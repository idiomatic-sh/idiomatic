//! Subtree-sharded `DescKeyCache` slot initialization, lazy ancestor/owner materialization, and CSR posting recording.

use super::super::constants::{
    DESC_MAP_RETAIN_CAP, DESC_RECYCLE_SLOTS_CAP, MEMO_RETAIN_CAP, SCRATCH_RETAIN_CAP,
};
use super::super::schema::{
    AbsCountOff, AncPoolIdx, BucketHeadIdx, BuildBucketLink, BuildDepth, BuildGen, BuildMultiHead,
    BuildOpenFrame, CachedAncNode, CachedDescNode, CandMatSpec, DescBucketKey, DescBucketRef,
    HashedKey, KeyHash, NO_ANC_PARENT, NO_MST_OFFSET, NO_OWNER_IDX, OwnerIdx, OwnerInterval,
    OwnerKey, PreorderPos, RecycledDescSlot, RecycledEdgeList, SpanPos, StopRegionId, WorkSteps,
};
use super::super::types::{BuildScratchMarks, BuildSweepSpec, DescKeyCache, DescKeyIndex};
use super::anc_counts;
use crate::direct_match::concepts::program_ir::schema::AncCountQuery;
use crate::direct_match::concepts::vm_ir::schema::DescAncDepth;
use rustc_hash::{FxBuildHasher, FxHashMap};
use ryo_language::connection::errors::WalkError;
use ryo_language::{Count, Flag, Offset};

/// Construct an empty sparse subtree-sharded `DescKeyIndex` slot (zero heap allocations).
pub(super) fn empty_desc_index<Node>() -> DescKeyIndex<Node> {
    DescKeyIndex {
        root_exit: PreorderPos(0),
        cands: Vec::new(),
        anc_pool: Vec::new(),
        owners: Vec::new(),
        owner_lookup: FxHashMap::with_hasher(FxBuildHasher),
        cand_abs_anc_counts: Vec::new(),
        owner_abs_anc_counts: Vec::new(),
        buckets: FxHashMap::with_hasher(FxBuildHasher),
        bucket_preorder: Vec::new(),
        bucket_mst_starts: Vec::new(),
        build_gen: BuildGen(0),
        build_depth: BuildDepth(0),
    }
}

/// Construct a `DescKeyIndex` slot backed by recycled lifetime-free worker buffers (zero alloc on warm reuse).
pub(super) fn desc_index_from_recycled<Node>(recycled: RecycledDescSlot) -> DescKeyIndex<Node> {
    DescKeyIndex {
        root_exit: PreorderPos(0),
        cands: Vec::new(),
        anc_pool: recycled.anc_pool,
        owners: Vec::new(),
        owner_lookup: recycled.owner_lookup,
        cand_abs_anc_counts: recycled.cand_abs_anc_counts,
        owner_abs_anc_counts: recycled.owner_abs_anc_counts,
        buckets: recycled.buckets,
        bucket_preorder: recycled.bucket_preorder,
        bucket_mst_starts: recycled.bucket_mst_starts,
        build_gen: BuildGen(0),
        build_depth: BuildDepth(0),
    }
}

/// Clear and capacity-cap all payload buffers owned by a superseded unpinned `DescKeyIndex` slot.
pub(super) fn release_desc_index_payload<Node>(slot: &mut DescKeyIndex<Node>) {
    slot.root_exit = PreorderPos(0);
    slot.cands.clear();
    if slot.cands.capacity() > SCRATCH_RETAIN_CAP {
        slot.cands.shrink_to(SCRATCH_RETAIN_CAP);
    }
    slot.owners.clear();
    if slot.owners.capacity() > SCRATCH_RETAIN_CAP {
        slot.owners.shrink_to(SCRATCH_RETAIN_CAP);
    }
    slot.anc_pool.clear();
    if slot.anc_pool.capacity() > SCRATCH_RETAIN_CAP {
        slot.anc_pool.shrink_to(SCRATCH_RETAIN_CAP);
    }
    slot.owner_lookup.clear();
    if slot.owner_lookup.capacity() > DESC_MAP_RETAIN_CAP {
        slot.owner_lookup.shrink_to(DESC_MAP_RETAIN_CAP);
    }
    slot.cand_abs_anc_counts.clear();
    if slot.cand_abs_anc_counts.capacity() > SCRATCH_RETAIN_CAP {
        slot.cand_abs_anc_counts.shrink_to(SCRATCH_RETAIN_CAP);
    }
    slot.owner_abs_anc_counts.clear();
    if slot.owner_abs_anc_counts.capacity() > SCRATCH_RETAIN_CAP {
        slot.owner_abs_anc_counts.shrink_to(SCRATCH_RETAIN_CAP);
    }
    slot.buckets.clear();
    if slot.buckets.capacity() > DESC_MAP_RETAIN_CAP {
        slot.buckets.shrink_to(DESC_MAP_RETAIN_CAP);
    }
    slot.bucket_preorder.clear();
    if slot.bucket_preorder.capacity() > SCRATCH_RETAIN_CAP {
        slot.bucket_preorder.shrink_to(SCRATCH_RETAIN_CAP);
    }
    slot.bucket_mst_starts.clear();
    if slot.bucket_mst_starts.capacity() > SCRATCH_RETAIN_CAP {
        slot.bucket_mst_starts.shrink_to(SCRATCH_RETAIN_CAP);
    }
}

/// Truncate a re-entrant scratch vector back to `base`, shrinking oversized capacity at the empty boundary.
#[inline]
pub(super) fn rewind_scratch_vec<T>(buf: &mut Vec<T>, base: Count) {
    buf.truncate(base.0);
    if base.0 == 0 && buf.capacity() > SCRATCH_RETAIN_CAP {
        buf.shrink_to(SCRATCH_RETAIN_CAP);
    }
}

impl<Node> DescKeyCache<Node> {
    /// Reset all per-program descendant shards and lookup tables while retaining warm slot capacities.
    pub(super) fn reset_for_program(&mut self) {
        self.free_slots.clear();
        if self.free_slots.capacity() > SCRATCH_RETAIN_CAP {
            self.free_slots.shrink_to(SCRATCH_RETAIN_CAP);
        }
        for (idx, slot) in self.slots.iter_mut().enumerate() {
            release_desc_index_payload(slot);
            slot.build_gen = BuildGen(0);
            slot.build_depth = BuildDepth(0);
            self.free_slots.push(Count(idx));
        }
        for mut list in self.edge_lists.drain(..) {
            if self.recycled_edge_lists.len() >= DESC_RECYCLE_SLOTS_CAP {
                break;
            }
            if list.root_to_entry.capacity() == 0 && list.depth_counts.is_empty() {
                continue;
            }
            list.root_to_entry.clear();
            if list.root_to_entry.capacity() > DESC_MAP_RETAIN_CAP {
                list.root_to_entry.shrink_to(DESC_MAP_RETAIN_CAP);
            }
            list.depth_counts.clear();
            self.recycled_edge_lists.push(RecycledEdgeList {
                root_to_entry: list.root_to_entry,
                depth_counts: list.depth_counts,
            });
        }
        self.slot_lookup.clear();
        if self.slot_lookup.capacity() > MEMO_RETAIN_CAP {
            self.slot_lookup.shrink_to(MEMO_RETAIN_CAP);
        }
        self.stop_nodes.clear();
        if self.stop_nodes.capacity() > SCRATCH_RETAIN_CAP {
            self.stop_nodes.shrink_to(SCRATCH_RETAIN_CAP);
        }
        self.stop_node_lookup.clear();
        if self.stop_node_lookup.capacity() > MEMO_RETAIN_CAP {
            self.stop_node_lookup.shrink_to(MEMO_RETAIN_CAP);
        }
        for mut stop_cache in self.stop_caches.drain(..) {
            if self.recycled_stop_vecs.len() >= DESC_RECYCLE_SLOTS_CAP {
                break;
            }
            stop_cache.stops.clear();
            if stop_cache.stops.capacity() > SCRATCH_RETAIN_CAP {
                stop_cache.stops.shrink_to(SCRATCH_RETAIN_CAP);
            }
            self.recycled_stop_vecs.push(stop_cache.stops);
        }
        self.stop_cache_lookup.clear();
        if self.stop_cache_lookup.capacity() > MEMO_RETAIN_CAP {
            self.stop_cache_lookup.shrink_to(MEMO_RETAIN_CAP);
        }
        self.build_dfs_stack.clear();
        if self.build_dfs_stack.capacity() > SCRATCH_RETAIN_CAP {
            self.build_dfs_stack.shrink_to(SCRATCH_RETAIN_CAP);
        }
        self.build_open_stack.clear();
        if self.build_open_stack.capacity() > SCRATCH_RETAIN_CAP {
            self.build_open_stack.shrink_to(SCRATCH_RETAIN_CAP);
        }
        self.build_abs_counts.clear();
        if self.build_abs_counts.capacity() > SCRATCH_RETAIN_CAP {
            self.build_abs_counts.shrink_to(SCRATCH_RETAIN_CAP);
        }
        self.build_frame_abs.clear();
        if self.build_frame_abs.capacity() > SCRATCH_RETAIN_CAP {
            self.build_frame_abs.shrink_to(SCRATCH_RETAIN_CAP);
        }
        self.build_links.clear();
        if self.build_links.capacity() > SCRATCH_RETAIN_CAP {
            self.build_links.shrink_to(SCRATCH_RETAIN_CAP);
        }
        self.build_multi_heads.clear();
        if self.build_multi_heads.capacity() > SCRATCH_RETAIN_CAP {
            self.build_multi_heads.shrink_to(SCRATCH_RETAIN_CAP);
        }
        self.pending_nested.clear();
        if self.pending_nested.capacity() > SCRATCH_RETAIN_CAP {
            self.pending_nested.shrink_to(SCRATCH_RETAIN_CAP);
        }
        self.active_pinned = BuildDepth(0);
    }

    /// Initialize `slots[dslot]` for an active `build_desc_index` sweep, returning its `build_gen`.
    pub(super) fn init_desc_index_slot(&mut self, dslot: Count) -> Result<BuildGen, WalkError> {
        self.next_gen = BuildGen(self.next_gen.0.wrapping_add(1));
        let build_gen = self.next_gen;
        let idx_slot = self.slots.get_mut(dslot.0).ok_or(WalkError::Library)?;
        release_desc_index_payload(idx_slot);
        idx_slot.build_gen = build_gen;
        let was_zero = idx_slot.build_depth == BuildDepth(0);
        idx_slot.build_depth = BuildDepth(
            idx_slot
                .build_depth
                .0
                .checked_add(1)
                .ok_or(WalkError::Library)?,
        );
        if was_zero {
            self.active_pinned = BuildDepth(
                self.active_pinned
                    .0
                    .checked_add(1)
                    .ok_or(WalkError::Library)?,
            );
            if self.active_pinned > self.peak_pinned {
                self.peak_pinned = self.active_pinned;
            }
        }
        Ok(build_gen)
    }

    /// Checked unpinning of `slots[dslot]` after `build_desc_index` completes.
    pub(super) fn unpin_slot(&mut self, dslot: Count) -> Result<(), WalkError> {
        let idx_slot = self.slots.get_mut(dslot.0).ok_or(WalkError::Library)?;
        let was_one = idx_slot.build_depth == BuildDepth(1);
        idx_slot.build_depth = BuildDepth(
            idx_slot
                .build_depth
                .0
                .checked_sub(1)
                .ok_or(WalkError::Library)?,
        );
        if was_one {
            self.active_pinned = BuildDepth(
                self.active_pinned
                    .0
                    .checked_sub(1)
                    .ok_or(WalkError::Library)?,
            );
        }
        Ok(())
    }

    /// Lazily materialize the 8-byte parent-linked `anc_pool` chain referencing recorded `owners`.
    fn materialize_anc_head(
        &mut self,
        mat: CandMatSpec,
        open_len: Count,
    ) -> Result<AncPoolIdx, WalkError> {
        let idx_slot = self.slots.get_mut(mat.dslot.0).ok_or(WalkError::Library)?;
        if mat.track_anc_pool == Flag::Lowered || open_len.0 <= mat.open_base.0 {
            return Ok(NO_ANC_PARENT);
        }
        if mat.anc_depth == DescAncDepth::Bounded(1) {
            let top = self
                .build_open_stack
                .get_mut(open_len.0 - 1)
                .ok_or(WalkError::Library)?;
            if top.anc_pool_idx == NO_ANC_PARENT {
                let Ok(head_raw) = u32::try_from(idx_slot.anc_pool.len()) else {
                    return Err(WalkError::Library);
                };
                let head = AncPoolIdx(head_raw);
                if head == NO_ANC_PARENT || top.owner_idx == NO_OWNER_IDX {
                    return Err(WalkError::Library);
                }
                idx_slot.anc_pool.push(CachedAncNode {
                    owner_idx: top.owner_idx,
                    parent: NO_ANC_PARENT,
                });
                top.anc_pool_idx = head;
            }
            return Ok(top.anc_pool_idx);
        }
        let mut first_unmat = open_len.0;
        for pos in (mat.open_base.0..open_len.0).rev() {
            let frame = self.build_open_stack.get(pos).ok_or(WalkError::Library)?;
            if frame.anc_pool_idx != NO_ANC_PARENT {
                break;
            }
            first_unmat = pos;
        }
        let mut parent_idx = if first_unmat > mat.open_base.0 {
            self.build_open_stack
                .get(first_unmat - 1)
                .ok_or(WalkError::Library)?
                .anc_pool_idx
        } else {
            NO_ANC_PARENT
        };
        for pos in first_unmat..open_len.0 {
            let frame = self
                .build_open_stack
                .get_mut(pos)
                .ok_or(WalkError::Library)?;
            let Ok(head_raw) = u32::try_from(idx_slot.anc_pool.len()) else {
                return Err(WalkError::Library);
            };
            let head = AncPoolIdx(head_raw);
            if head == NO_ANC_PARENT || frame.owner_idx == NO_OWNER_IDX {
                return Err(WalkError::Library);
            }
            idx_slot.anc_pool.push(CachedAncNode {
                owner_idx: frame.owner_idx,
                parent: parent_idx,
            });
            frame.anc_pool_idx = head;
            parent_idx = head;
        }
        Ok(parent_idx)
    }

    /// Lazily record `OwnerInterval`, `owner_lookup`, and `owner_abs_anc_counts` for live open ancestors.
    fn record_open_owners(&mut self, mat: CandMatSpec, open_len: Count) -> Result<(), WalkError>
    where
        Node: Copy,
    {
        if open_len.0 <= mat.open_base.0 {
            return Ok(());
        }
        let idx_slot = self.slots.get_mut(mat.dslot.0).ok_or(WalkError::Library)?;
        let mut first_unrec = open_len.0;
        for pos in (mat.open_base.0..open_len.0).rev() {
            let frame = self.build_open_stack.get(pos).ok_or(WalkError::Library)?;
            if frame.owner_idx != NO_OWNER_IDX {
                break;
            }
            first_unrec = pos;
        }
        for pos in first_unrec..open_len.0 {
            let frame = self
                .build_open_stack
                .get_mut(pos)
                .ok_or(WalkError::Library)?;
            let abs_off = if mat.track_counts == Flag::Raised {
                let Ok(off_raw) = u32::try_from(idx_slot.owner_abs_anc_counts.len()) else {
                    return Err(WalkError::Library);
                };
                let Ok(src_lo) = usize::try_from(frame.abs_off.0) else {
                    return Err(WalkError::Library);
                };
                let src_hi = src_lo
                    .checked_add(mat.query_len.0)
                    .ok_or(WalkError::Library)?;
                let snap = self
                    .build_frame_abs
                    .get(src_lo..src_hi)
                    .ok_or(WalkError::Library)?;
                idx_slot.owner_abs_anc_counts.extend_from_slice(snap);
                AbsCountOff(off_raw)
            } else {
                AbsCountOff(0)
            };
            let Ok(owner_raw) = u32::try_from(idx_slot.owners.len()) else {
                return Err(WalkError::Library);
            };
            let owner_idx = OwnerIdx(owner_raw);
            if owner_idx == NO_OWNER_IDX {
                return Err(WalkError::Library);
            }
            let prev_head = if owner_idx.0 > 0 {
                let key = OwnerKey {
                    start: frame.start,
                    end: frame.end,
                    kind: frame.kind,
                    depth: frame.depth,
                };
                let head = match idx_slot.owner_lookup.get(&key) {
                    Some(&existing) => existing,
                    None => NO_OWNER_IDX,
                };
                idx_slot.owner_lookup.extend([(key, owner_idx)]);
                head
            } else {
                NO_OWNER_IDX
            };
            idx_slot.owners.push(OwnerInterval {
                node: frame.node,
                kind: frame.kind,
                next_same_key: prev_head,
                enter: frame.enter,
                exit: PreorderPos(0),
                stop_region: frame.child_stop,
                abs_off,
            });
            frame.owner_idx = owner_idx;
        }
        Ok(())
    }

    /// Lazily materialize `owners`, 8-byte `anc_pool`, counts, and `cands`, returning `cand_idx`.
    pub(super) fn append_materialized_cand(
        &mut self,
        mat: CandMatSpec,
        node: Node,
        start: Offset,
        enter: PreorderPos,
    ) -> Result<Count, WalkError>
    where
        Node: Copy,
    {
        let open_len = Count(self.build_open_stack.len());
        self.record_open_owners(mat, open_len)?;
        let anc_head = self.materialize_anc_head(mat, open_len)?;
        let idx_slot = self.slots.get_mut(mat.dslot.0).ok_or(WalkError::Library)?;
        if mat.track_counts == Flag::Raised {
            let abs_hi = mat
                .abs_base
                .0
                .checked_add(mat.query_len.0)
                .ok_or(WalkError::Library)?;
            let running = self
                .build_abs_counts
                .get(mat.abs_base.0..abs_hi)
                .ok_or(WalkError::Library)?;
            idx_slot.cand_abs_anc_counts.extend_from_slice(running);
        }
        let cand_idx = Count(idx_slot.cands.len());
        idx_slot.cands.push(CachedDescNode {
            node,
            start,
            enter,
            anc_head,
        });
        self.total_built_cands = WorkSteps(self.total_built_cands.0.saturating_add(1));
        Ok(cand_idx)
    }

    /// Snapshot the current running `abs_counts` slice onto `build_frame_abs`, returning its offset.
    pub(super) fn push_frame_abs_snapshot(
        &mut self,
        abs_base: Count,
        query_len: Count,
    ) -> Result<AbsCountOff, WalkError> {
        let Ok(off_raw) = u32::try_from(self.build_frame_abs.len()) else {
            return Err(WalkError::Library);
        };
        let abs_hi = abs_base
            .0
            .checked_add(query_len.0)
            .ok_or(WalkError::Library)?;
        let running = self
            .build_abs_counts
            .get(abs_base.0..abs_hi)
            .ok_or(WalkError::Library)?;
        self.build_frame_abs.extend_from_slice(running);
        Ok(AbsCountOff(off_raw))
    }

    /// Pop the top finished `BuildOpenFrame`, patch its `OwnerInterval::exit`, and unwind counts.
    pub(super) fn pop_open_frame(
        &mut self,
        cfg: BuildSweepSpec,
        exit_enter: PreorderPos,
        queries: &[AncCountQuery],
    ) -> Result<BuildOpenFrame<Node>, WalkError> {
        let popped = self.build_open_stack.pop().ok_or(WalkError::Library)?;
        if popped.owner_idx != NO_OWNER_IDX {
            let Ok(oidx) = usize::try_from(popped.owner_idx.0) else {
                return Err(WalkError::Library);
            };
            let owner = self
                .slots
                .get_mut(cfg.mat.dslot.0)
                .ok_or(WalkError::Library)?
                .owners
                .get_mut(oidx)
                .ok_or(WalkError::Library)?;
            owner.exit = exit_enter;
        }
        if cfg.mat.track_counts == Flag::Raised {
            let abs_hi = cfg
                .mat
                .abs_base
                .0
                .checked_add(cfg.mat.query_len.0)
                .ok_or(WalkError::Library)?;
            let abs_slice = self
                .build_abs_counts
                .get_mut(cfg.mat.abs_base.0..abs_hi)
                .ok_or(WalkError::Library)?;
            anc_counts::anc_counts_sub_kind(abs_slice, queries, popped.kind)?;
            let Ok(prev_frame_abs) = usize::try_from(popped.abs_off.0) else {
                return Err(WalkError::Library);
            };
            self.truncate_frame_abs(Count(prev_frame_abs));
        }
        Ok(popped)
    }

    /// Push a new `BuildOpenFrame` onto `build_open_stack` and update `build_abs_counts`.
    pub(super) fn push_open_frame(
        &mut self,
        cfg: BuildSweepSpec,
        frame: BuildOpenFrame<Node>,
        queries: &[AncCountQuery],
    ) -> Result<(), WalkError> {
        let abs_off = if cfg.mat.track_counts == Flag::Raised {
            self.push_frame_abs_snapshot(cfg.mat.abs_base, cfg.mat.query_len)?
        } else {
            AbsCountOff(0)
        };
        let mut pushed = frame;
        let pushed_kind = pushed.kind;
        pushed.abs_off = abs_off;
        self.build_open_stack.push(pushed);
        if cfg.mat.track_counts == Flag::Raised {
            let abs_hi = cfg
                .mat
                .abs_base
                .0
                .checked_add(cfg.mat.query_len.0)
                .ok_or(WalkError::Library)?;
            let abs_slice = self
                .build_abs_counts
                .get_mut(cfg.mat.abs_base.0..abs_hi)
                .ok_or(WalkError::Library)?;
            anc_counts::anc_counts_add_kind(abs_slice, queries, pushed_kind)?;
        }
        Ok(())
    }

    /// Record the final exclusive preorder exit ordinal `root_exit` on `slots[dslot]`.
    pub(super) fn seal_root_exit(
        &mut self,
        dslot: Count,
        root_exit: PreorderPos,
    ) -> Result<(), WalkError> {
        let idx_slot = self.slots.get_mut(dslot.0).ok_or(WalkError::Library)?;
        idx_slot.root_exit = root_exit;
        Ok(())
    }

    /// Insert one concrete `(hash_val, stop_region)` posting into `slots[dslot]` during an active build.
    fn record_one_desc_hash(
        &mut self,
        dslot: Count,
        hash_val: KeyHash,
        stop_region: StopRegionId,
        cand_idx: Count,
    ) -> Result<(), WalkError> {
        let Ok(cand_raw) = u32::try_from(cand_idx.0) else {
            return Err(WalkError::Library);
        };
        let cand_owner = OwnerIdx(cand_raw);
        let bucket_key = DescBucketKey {
            hash: hash_val,
            stop_region,
        };
        let idx_slot = self.slots.get_mut(dslot.0).ok_or(WalkError::Library)?;
        match idx_slot.buckets.get_mut(&bucket_key) {
            Some(entry) => match *entry {
                DescBucketRef::One(first) => {
                    if first == cand_idx {
                        return Ok(());
                    }
                    let Ok(first_raw) = u32::try_from(first.0) else {
                        return Err(WalkError::Library);
                    };
                    let Ok(head_raw) = u32::try_from(self.build_multi_heads.len()) else {
                        return Err(WalkError::Library);
                    };
                    let head_idx = BucketHeadIdx(head_raw);
                    self.build_multi_heads.push(BuildMultiHead {
                        key: bucket_key,
                        len: SpanPos(2),
                        last_cand: cand_owner,
                        write_pos: SpanPos(0),
                        written: SpanPos(0),
                        prev_start: Offset(0),
                        non_monotonic: Flag::Lowered,
                    });
                    self.build_links.push(BuildBucketLink {
                        head_idx,
                        cand_idx: OwnerIdx(first_raw),
                    });
                    self.build_links.push(BuildBucketLink {
                        head_idx,
                        cand_idx: cand_owner,
                    });
                    *entry = DescBucketRef::Span {
                        start: SpanPos(head_raw),
                        len: SpanPos(2),
                        mst_off: NO_MST_OFFSET,
                    };
                }
                DescBucketRef::Span { start, .. } => {
                    let Ok(head_usize) = usize::try_from(start.0) else {
                        return Err(WalkError::Library);
                    };
                    let head = self
                        .build_multi_heads
                        .get_mut(head_usize)
                        .ok_or(WalkError::Library)?;
                    if head.last_cand == cand_owner {
                        return Ok(());
                    }
                    head.len = SpanPos(head.len.0.checked_add(1).ok_or(WalkError::Library)?);
                    head.last_cand = cand_owner;
                    let new_len = head.len;
                    self.build_links.push(BuildBucketLink {
                        head_idx: BucketHeadIdx(start.0),
                        cand_idx: cand_owner,
                    });
                    *entry = DescBucketRef::Span {
                        start,
                        len: new_len,
                        mst_off: NO_MST_OFFSET,
                    };
                }
            },
            None => {
                idx_slot
                    .buckets
                    .extend([(bucket_key, DescBucketRef::One(cand_idx))]);
            }
        }
        Ok(())
    }

    /// Insert a hashed descendant key for candidate index `cand_idx` and `stop_region` into `slots[dslot]`.
    pub(super) fn record_desc_key_hash(
        &mut self,
        dslot: Count,
        key_hash: HashedKey,
        stop_region: StopRegionId,
        cand_idx: Count,
    ) -> Result<(), WalkError> {
        match key_hash {
            HashedKey::One(hash_val) => {
                self.record_one_desc_hash(dslot, hash_val, stop_region, cand_idx)
            }
            HashedKey::Two(first_hash, second_hash) => {
                self.record_one_desc_hash(dslot, first_hash, stop_region, cand_idx)?;
                if second_hash != first_hash {
                    self.record_one_desc_hash(dslot, second_hash, stop_region, cand_idx)?;
                }
                Ok(())
            }
        }
    }

    /// Lazily materialize a pending `KeyedNested` candidate on its first key hit and record `key_hash`.
    pub(super) fn record_pending_desc_key(
        &mut self,
        dslot: Count,
        pending_idx: Count,
        key_hash: HashedKey,
        stop_region: StopRegionId,
    ) -> Result<(), WalkError>
    where
        Node: Copy,
    {
        let pending = self
            .pending_nested
            .get(pending_idx.0)
            .copied()
            .ok_or(WalkError::Library)?;
        if pending.mat.dslot != dslot {
            return Err(WalkError::Library);
        }
        let cand_idx = if pending.materialized == NO_OWNER_IDX {
            let idx = self.append_materialized_cand(
                pending.mat,
                pending.node,
                pending.start,
                pending.enter,
            )?;
            let Ok(idx_raw) = u32::try_from(idx.0) else {
                return Err(WalkError::Library);
            };
            let idx_owner = OwnerIdx(idx_raw);
            if idx_owner == NO_OWNER_IDX {
                return Err(WalkError::Library);
            }
            let slot = self
                .pending_nested
                .get_mut(pending_idx.0)
                .ok_or(WalkError::Library)?;
            slot.materialized = idx_owner;
            idx
        } else {
            let Ok(idx_usize) = usize::try_from(pending.materialized.0) else {
                return Err(WalkError::Library);
            };
            Count(idx_usize)
        };
        self.record_desc_key_hash(dslot, key_hash, stop_region, cand_idx)
    }

    /// Rewind `pending_nested` back to `base`, capping oversized capacity when emptied (`base == 0`).
    #[inline]
    pub(super) fn truncate_pending_nested(&mut self, base: Count) {
        rewind_scratch_vec(&mut self.pending_nested, base);
    }

    /// Rewind `build_frame_abs` back to `len`, capping oversized capacity when emptied (`len == 0`).
    #[inline]
    pub(super) fn truncate_frame_abs(&mut self, len: Count) {
        rewind_scratch_vec(&mut self.build_frame_abs, len);
    }

    /// Rewind all re-entrant build-time scratch stacks back to their saved base watermarks.
    pub(super) fn release_build_scratch(&mut self, marks: BuildScratchMarks) {
        rewind_scratch_vec(&mut self.build_dfs_stack, marks.dfs);
        rewind_scratch_vec(&mut self.build_open_stack, marks.open);
        rewind_scratch_vec(&mut self.build_abs_counts, marks.abs_counts);
        rewind_scratch_vec(&mut self.build_frame_abs, marks.frame_abs);
        rewind_scratch_vec(&mut self.build_links, marks.links);
        rewind_scratch_vec(&mut self.build_multi_heads, marks.heads);
    }
}
