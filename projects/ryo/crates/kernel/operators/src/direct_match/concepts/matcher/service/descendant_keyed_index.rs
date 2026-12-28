//! Subtree-sharded `DescKeyCache` slot initialization, lazy ancestor/owner materialization, and CSR posting recording.

use super::super::constants::SCRATCH_RETAIN_CAP;
use super::super::types::{
    BuildBucketLink, BuildMultiHead, BuildOpenFrame, CachedAncNode, CachedDescNode, CandMatSpec,
    DescBucketRef, DescKeyCache, DescKeyIndex, HashedKey, KeyHash, NO_ANC_PARENT, NO_MST_OFFSET,
    NO_OWNER_IDX, OwnerInterval, OwnerKey, RecycledDescSlot, RecycledEdgeList,
};
use super::descendant_keyed::BuildSweepSpec;
use crate::direct_match::concepts::vm_ir::schema::DescAncDepth;
use crate::direct_match::schema::internal::AncCountQuery;
use rustc_hash::FxHashMap;
use ryo_language::connection::errors::WalkError;
use ryo_language::{Count, Flag};

/// Resolved shard hit metadata returned by `DescKeyCache::lookup_existing_shard`.
#[derive(Clone, Copy)]
pub(super) struct ShardHit {
    /// Slot index in `DescKeyCache::slots`.
    pub(super) dslot: usize,
    /// Monotonic build generation of `slots[dslot]`.
    pub(super) build_gen: u64,
    /// Shard-local preorder `enter` ordinal of `owner_node`.
    pub(super) owner_enter: u32,
    /// Exclusive shard-local preorder `exit` ordinal of `owner_node`.
    pub(super) owner_exit: u32,
    /// Stop-region identifier applicable to direct descendants of `owner_node`.
    pub(super) owner_region: u32,
    /// Start offset in `owner_abs_anc_counts` (0 when `anc_count_queries` is empty).
    pub(super) owner_abs_off: usize,
}

/// Result of looking up `(edge, owner_node)` in `DescKeyCache`'s structural subtree shards.
#[derive(Clone, Copy)]
pub(super) enum ShardLookup {
    /// Owner is a proven structural member of an existing non-empty shard with resolved interval and metadata.
    Hit(ShardHit),
    /// Owner is a proven structural member of an existing shard containing zero matching candidates.
    Empty,
    /// Owner is not a structural member of any existing shard; caller should check needles and build a shard.
    Miss,
}

/// Allocated slot and shard-registry index returned by `DescKeyCache::alloc_shard`.
#[derive(Clone, Copy)]
pub(super) struct AllocatedShard {
    /// Index in `DescKeyCache::slots` (reused from `free_slots` when available).
    pub(super) dslot: usize,
    /// Index in `DescKeyCache::edge_lists` owning this shard registration.
    pub(super) edge_idx: usize,
}

/// Construct an empty sparse subtree-sharded `DescKeyIndex` slot (zero heap allocations).
pub(super) fn empty_desc_index<Node>() -> DescKeyIndex<Node> {
    DescKeyIndex {
        root_exit: 0,
        cands: Vec::new(),
        anc_pool: Vec::new(),
        owners: Vec::new(),
        owner_lookup: FxHashMap::default(),
        cand_abs_anc_counts: Vec::new(),
        owner_abs_anc_counts: Vec::new(),
        buckets: FxHashMap::default(),
        bucket_preorder: Vec::new(),
        bucket_mst_starts: Vec::new(),
        build_gen: 0,
        build_depth: 0,
    }
}

/// Construct a `DescKeyIndex` slot backed by recycled lifetime-free worker buffers (zero alloc on warm reuse).
pub(super) fn desc_index_from_recycled<Node>(recycled: RecycledDescSlot) -> DescKeyIndex<Node> {
    DescKeyIndex {
        root_exit: 0,
        cands: Vec::new(),
        anc_pool: recycled.anc_pool,
        owners: Vec::new(),
        owner_lookup: recycled.owner_lookup,
        cand_abs_anc_counts: recycled.cand_abs_anc_counts,
        owner_abs_anc_counts: recycled.owner_abs_anc_counts,
        buckets: recycled.buckets,
        bucket_preorder: recycled.bucket_preorder,
        bucket_mst_starts: recycled.bucket_mst_starts,
        build_gen: 0,
        build_depth: 0,
    }
}

/// Clear and capacity-cap all payload buffers owned by a superseded unpinned `DescKeyIndex` slot
/// while preserving warm lifetime-free capacities for subsequent `free_slots` reuse.
pub(super) fn release_desc_index_payload<Node>(slot: &mut DescKeyIndex<Node>) {
    slot.root_exit = 0;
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
    if slot.owner_lookup.capacity() > SCRATCH_RETAIN_CAP {
        slot.owner_lookup.shrink_to(SCRATCH_RETAIN_CAP);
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
    if slot.buckets.capacity() > SCRATCH_RETAIN_CAP {
        slot.buckets.shrink_to(SCRATCH_RETAIN_CAP);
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

/// Scoped helper rewinding a re-entrant scratch stack to `base`, capping oversized capacity when emptied (`base == 0`).
pub(super) struct StackRewind<'a, T> {
    /// Borrowed scratch buffer to truncate.
    buf: &'a mut Vec<T>,
    /// Target watermark length.
    base: usize,
}

impl<'a, T> StackRewind<'a, T> {
    /// Construct a rewind operation truncating `buf` to `base`.
    #[inline]
    pub(super) const fn new(buf: &'a mut Vec<T>, base: usize) -> Self {
        Self { buf, base }
    }

    /// Truncate the borrowed stack to `base`, shrinking capacity to `SCRATCH_RETAIN_CAP` once at the empty boundary.
    #[inline]
    pub(super) fn apply(self) {
        self.buf.truncate(self.base);
        if self.base == 0 && self.buf.capacity() > SCRATCH_RETAIN_CAP {
            self.buf.shrink_to(SCRATCH_RETAIN_CAP);
        }
    }
}

impl<Node> DescKeyCache<Node> {
    /// Reset all per-program descendant shards and lookup tables while retaining warm slot capacities.
    pub(super) fn reset_for_program(&mut self) {
        const RECYCLE_CAP: usize = 32;
        self.free_slots.clear();
        for (idx, slot) in self.slots.iter_mut().enumerate() {
            release_desc_index_payload(slot);
            slot.build_gen = 0;
            slot.build_depth = 0;
            self.free_slots.push(idx);
        }
        for mut list in self.edge_lists.drain(..) {
            if self.recycled_edge_lists.len() >= RECYCLE_CAP {
                break;
            }
            if list.root_to_entry.capacity() == 0 && list.depth_counts.is_empty() {
                continue;
            }
            list.root_to_entry.clear();
            if list.root_to_entry.capacity() > SCRATCH_RETAIN_CAP {
                list.root_to_entry.shrink_to(SCRATCH_RETAIN_CAP);
            }
            list.depth_counts.clear();
            self.recycled_edge_lists.push(RecycledEdgeList {
                root_to_entry: list.root_to_entry,
                depth_counts: list.depth_counts,
            });
        }
        self.slot_lookup.clear();
        self.stop_nodes.clear();
        self.stop_node_lookup.clear();
        for mut stop_cache in self.stop_caches.drain(..) {
            if self.recycled_stop_vecs.len() >= RECYCLE_CAP {
                break;
            }
            stop_cache.stops.clear();
            if stop_cache.stops.capacity() > SCRATCH_RETAIN_CAP {
                stop_cache.stops.shrink_to(SCRATCH_RETAIN_CAP);
            }
            self.recycled_stop_vecs.push(stop_cache.stops);
        }
        self.stop_cache_lookup.clear();
        self.build_dfs_stack.clear();
        self.build_open_stack.clear();
        self.build_abs_counts.clear();
        self.build_frame_abs.clear();
        self.build_links.clear();
        self.build_multi_heads.clear();
        self.pending_nested.clear();
        self.active_pinned = 0;
    }

    /// Initialize `slots[dslot]` for an active `build_desc_index` sweep, returning its `build_gen`.
    pub(super) fn init_desc_index_slot(&mut self, dslot: usize) -> Result<u64, WalkError> {
        self.next_gen = self.next_gen.wrapping_add(1);
        let build_gen = self.next_gen;
        let idx_slot = self.slots.get_mut(dslot).ok_or(WalkError::Library)?;
        idx_slot.root_exit = 0;
        idx_slot.cands.clear();
        idx_slot.anc_pool.clear();
        idx_slot.owners.clear();
        idx_slot.owner_lookup.clear();
        idx_slot.cand_abs_anc_counts.clear();
        idx_slot.owner_abs_anc_counts.clear();
        idx_slot.buckets.clear();
        idx_slot.bucket_preorder.clear();
        idx_slot.bucket_mst_starts.clear();
        idx_slot.build_gen = build_gen;
        let was_zero = idx_slot.build_depth == 0;
        idx_slot.build_depth = idx_slot
            .build_depth
            .checked_add(1)
            .ok_or(WalkError::Library)?;
        if was_zero {
            self.active_pinned = self
                .active_pinned
                .checked_add(1)
                .ok_or(WalkError::Library)?;
            if self.active_pinned > self.peak_pinned {
                self.peak_pinned = self.active_pinned;
            }
        }
        Ok(build_gen)
    }

    /// Checked unpinning of `slots[dslot]` after `build_desc_index` completes (release-mode underflow error).
    pub(super) fn unpin_slot(&mut self, dslot: usize) -> Result<(), WalkError> {
        let idx_slot = self.slots.get_mut(dslot).ok_or(WalkError::Library)?;
        let was_one = idx_slot.build_depth == 1;
        idx_slot.build_depth = idx_slot
            .build_depth
            .checked_sub(1)
            .ok_or(WalkError::Library)?;
        if was_one {
            self.active_pinned = self
                .active_pinned
                .checked_sub(1)
                .ok_or(WalkError::Library)?;
        }
        Ok(())
    }

    /// Lazily materialize the 8-byte parent-linked `anc_pool` chain referencing recorded `owners`.
    fn materialize_anc_head(
        &mut self,
        mat: CandMatSpec,
        open_len: usize,
    ) -> Result<u32, WalkError> {
        let idx_slot = self.slots.get_mut(mat.dslot).ok_or(WalkError::Library)?;
        if mat.track_anc_pool == Flag::Lowered || open_len <= mat.open_base {
            return Ok(NO_ANC_PARENT);
        }
        if mat.anc_depth == DescAncDepth::Bounded(1) {
            let top = self
                .build_open_stack
                .get_mut(open_len - 1)
                .ok_or(WalkError::Library)?;
            if top.anc_pool_idx == NO_ANC_PARENT {
                let head = u32::try_from(idx_slot.anc_pool.len())
                    .ok()
                    .ok_or(WalkError::Library)?;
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
        let mut first_unmat = open_len;
        for pos in (mat.open_base..open_len).rev() {
            let frame = self.build_open_stack.get(pos).ok_or(WalkError::Library)?;
            if frame.anc_pool_idx != NO_ANC_PARENT {
                break;
            }
            first_unmat = pos;
        }
        let mut parent_idx = if first_unmat > mat.open_base {
            self.build_open_stack
                .get(first_unmat - 1)
                .ok_or(WalkError::Library)?
                .anc_pool_idx
        } else {
            NO_ANC_PARENT
        };
        for pos in first_unmat..open_len {
            let frame = self
                .build_open_stack
                .get_mut(pos)
                .ok_or(WalkError::Library)?;
            let head = u32::try_from(idx_slot.anc_pool.len())
                .ok()
                .ok_or(WalkError::Library)?;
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
    fn record_open_owners(&mut self, mat: CandMatSpec, open_len: usize) -> Result<(), WalkError>
    where
        Node: Copy,
    {
        if open_len <= mat.open_base {
            return Ok(());
        }
        let idx_slot = self.slots.get_mut(mat.dslot).ok_or(WalkError::Library)?;
        let mut first_unrec = open_len;
        for pos in (mat.open_base..open_len).rev() {
            let frame = self.build_open_stack.get(pos).ok_or(WalkError::Library)?;
            if frame.owner_idx != NO_OWNER_IDX {
                break;
            }
            first_unrec = pos;
        }
        for pos in first_unrec..open_len {
            let frame = self
                .build_open_stack
                .get_mut(pos)
                .ok_or(WalkError::Library)?;
            let abs_off = if mat.track_counts == Flag::Raised {
                let off_u32 = u32::try_from(idx_slot.owner_abs_anc_counts.len())
                    .ok()
                    .ok_or(WalkError::Library)?;
                let src_lo = usize::try_from(frame.abs_off)
                    .ok()
                    .ok_or(WalkError::Library)?;
                let src_hi = src_lo
                    .checked_add(mat.query_len)
                    .ok_or(WalkError::Library)?;
                let snap = self
                    .build_frame_abs
                    .get(src_lo..src_hi)
                    .ok_or(WalkError::Library)?;
                idx_slot.owner_abs_anc_counts.extend_from_slice(snap);
                off_u32
            } else {
                0
            };
            let owner_idx = u32::try_from(idx_slot.owners.len())
                .ok()
                .ok_or(WalkError::Library)?;
            if owner_idx == NO_OWNER_IDX {
                return Err(WalkError::Library);
            }
            let prev_head = if owner_idx > 0 {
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
                exit: 0,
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
        start: u32,
        enter: u32,
    ) -> Result<Count, WalkError>
    where
        Node: Copy,
    {
        let open_len = self.build_open_stack.len();
        self.record_open_owners(mat, open_len)?;
        let anc_head = self.materialize_anc_head(mat, open_len)?;
        let idx_slot = self.slots.get_mut(mat.dslot).ok_or(WalkError::Library)?;
        if mat.track_counts == Flag::Raised {
            let abs_hi = mat
                .abs_base
                .checked_add(mat.query_len)
                .ok_or(WalkError::Library)?;
            let running = self
                .build_abs_counts
                .get(mat.abs_base..abs_hi)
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
        self.total_built_cands = self.total_built_cands.saturating_add(1);
        Ok(cand_idx)
    }

    /// Snapshot the current running `abs_counts` slice onto `build_frame_abs`, returning its offset.
    pub(super) fn push_frame_abs_snapshot(
        &mut self,
        abs_base: usize,
        query_len: usize,
    ) -> Result<u32, WalkError> {
        let off = u32::try_from(self.build_frame_abs.len())
            .ok()
            .ok_or(WalkError::Library)?;
        let abs_hi = abs_base.checked_add(query_len).ok_or(WalkError::Library)?;
        let running = self
            .build_abs_counts
            .get(abs_base..abs_hi)
            .ok_or(WalkError::Library)?;
        self.build_frame_abs.extend_from_slice(running);
        Ok(off)
    }

    /// Pop the top finished `BuildOpenFrame`, patch its `OwnerInterval::exit`, and unwind counts.
    pub(super) fn pop_open_frame(
        &mut self,
        cfg: BuildSweepSpec,
        exit_enter: u32,
        queries: &[AncCountQuery],
    ) -> Result<BuildOpenFrame<Node>, WalkError> {
        let popped = self.build_open_stack.pop().ok_or(WalkError::Library)?;
        if popped.owner_idx != NO_OWNER_IDX {
            let oidx = usize::try_from(popped.owner_idx)
                .ok()
                .ok_or(WalkError::Library)?;
            let owner = self
                .slots
                .get_mut(cfg.mat.dslot)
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
                .checked_add(cfg.mat.query_len)
                .ok_or(WalkError::Library)?;
            let abs_slice = self
                .build_abs_counts
                .get_mut(cfg.mat.abs_base..abs_hi)
                .ok_or(WalkError::Library)?;
            super::cache::anc_counts_sub_kind(abs_slice, queries, popped.kind)?;
            let prev_frame_abs = usize::try_from(popped.abs_off)
                .ok()
                .ok_or(WalkError::Library)?;
            self.truncate_frame_abs(prev_frame_abs);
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
            0
        };
        let mut pushed = frame;
        let pushed_kind = pushed.kind;
        pushed.abs_off = abs_off;
        self.build_open_stack.push(pushed);
        if cfg.mat.track_counts == Flag::Raised {
            let abs_hi = cfg
                .mat
                .abs_base
                .checked_add(cfg.mat.query_len)
                .ok_or(WalkError::Library)?;
            let abs_slice = self
                .build_abs_counts
                .get_mut(cfg.mat.abs_base..abs_hi)
                .ok_or(WalkError::Library)?;
            super::cache::anc_counts_add_kind(abs_slice, queries, pushed_kind)?;
        }
        Ok(())
    }

    /// Record the final exclusive preorder exit ordinal `root_exit` on `slots[dslot]`.
    pub(super) fn seal_root_exit(&mut self, dslot: usize, root_exit: u32) -> Result<(), WalkError> {
        let idx_slot = self.slots.get_mut(dslot).ok_or(WalkError::Library)?;
        idx_slot.root_exit = root_exit;
        Ok(())
    }

    /// Insert one concrete `(hash_val, stop_region)` posting into `slots[dslot]` during an active build.
    fn record_one_desc_hash(
        &mut self,
        dslot: usize,
        hash_val: KeyHash,
        stop_region: u32,
        cand_idx: Count,
    ) -> Result<(), WalkError> {
        let cand_u32 = u32::try_from(cand_idx.0).ok().ok_or(WalkError::Library)?;
        let bucket_key = (hash_val, stop_region);
        let idx_slot = self.slots.get_mut(dslot).ok_or(WalkError::Library)?;
        match idx_slot.buckets.get_mut(&bucket_key) {
            Some(entry) => match *entry {
                DescBucketRef::One(first) => {
                    if first == cand_idx {
                        return Ok(());
                    }
                    let first_u32 = u32::try_from(first.0).ok().ok_or(WalkError::Library)?;
                    let head_idx = u32::try_from(self.build_multi_heads.len())
                        .ok()
                        .ok_or(WalkError::Library)?;
                    self.build_multi_heads.push(BuildMultiHead {
                        key: bucket_key,
                        len: 2,
                        last_cand: cand_u32,
                        write_pos: 0,
                        written: 0,
                        prev_start: 0,
                        non_monotonic: Flag::Lowered,
                    });
                    self.build_links.push(BuildBucketLink {
                        head_idx,
                        cand_idx: first_u32,
                    });
                    self.build_links.push(BuildBucketLink {
                        head_idx,
                        cand_idx: cand_u32,
                    });
                    *entry = DescBucketRef::Span {
                        start: head_idx,
                        len: 2,
                        mst_off: NO_MST_OFFSET,
                    };
                }
                DescBucketRef::Span { start, .. } => {
                    let head_usize = usize::try_from(start).ok().ok_or(WalkError::Library)?;
                    let head = self
                        .build_multi_heads
                        .get_mut(head_usize)
                        .ok_or(WalkError::Library)?;
                    if head.last_cand == cand_u32 {
                        return Ok(());
                    }
                    head.len = head.len.checked_add(1).ok_or(WalkError::Library)?;
                    head.last_cand = cand_u32;
                    let new_len = head.len;
                    self.build_links.push(BuildBucketLink {
                        head_idx: start,
                        cand_idx: cand_u32,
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
        dslot: usize,
        key_hash: HashedKey,
        stop_region: u32,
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
        dslot: usize,
        pending_idx: Count,
        key_hash: HashedKey,
        stop_region: u32,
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
            let idx_u32 = u32::try_from(idx.0).ok().ok_or(WalkError::Library)?;
            if idx_u32 == NO_OWNER_IDX {
                return Err(WalkError::Library);
            }
            let slot = self
                .pending_nested
                .get_mut(pending_idx.0)
                .ok_or(WalkError::Library)?;
            slot.materialized = idx_u32;
            idx
        } else {
            let idx_usize = usize::try_from(pending.materialized)
                .ok()
                .ok_or(WalkError::Library)?;
            Count(idx_usize)
        };
        self.record_desc_key_hash(dslot, key_hash, stop_region, cand_idx)
    }

    /// Rewind `pending_nested` back to `base`, capping oversized capacity when emptied (`base == 0`).
    #[inline]
    pub(super) fn truncate_pending_nested(&mut self, base: usize) {
        StackRewind::new(&mut self.pending_nested, base).apply();
    }

    /// Rewind `build_frame_abs` back to `len`, capping oversized capacity when emptied (`len == 0`).
    #[inline]
    pub(super) fn truncate_frame_abs(&mut self, len: usize) {
        StackRewind::new(&mut self.build_frame_abs, len).apply();
    }

    /// Rewind all re-entrant build-time scratch stacks back to their saved base watermarks,
    /// capping oversized capacity at the outermost build boundary (`base == 0`).
    pub(super) fn release_build_scratch(&mut self, marks: BuildScratchMarks) {
        StackRewind::new(&mut self.build_dfs_stack, marks.dfs).apply();
        StackRewind::new(&mut self.build_open_stack, marks.open).apply();
        StackRewind::new(&mut self.build_abs_counts, marks.abs_counts).apply();
        StackRewind::new(&mut self.build_frame_abs, marks.frame_abs).apply();
        StackRewind::new(&mut self.build_links, marks.links).apply();
        StackRewind::new(&mut self.build_multi_heads, marks.heads).apply();
    }
}

/// Saved re-entrant watermark bundle for `DescKeyCache::release_build_scratch`.
#[derive(Clone, Copy)]
pub(super) struct BuildScratchMarks {
    /// Watermark in `build_dfs_stack`.
    pub(super) dfs: usize,
    /// Watermark in `build_open_stack`.
    pub(super) open: usize,
    /// Watermark in `build_abs_counts`.
    pub(super) abs_counts: usize,
    /// Watermark in `build_frame_abs`.
    pub(super) frame_abs: usize,
    /// Watermark in `build_links`.
    pub(super) links: usize,
    /// Watermark in `build_multi_heads`.
    pub(super) heads: usize,
}
