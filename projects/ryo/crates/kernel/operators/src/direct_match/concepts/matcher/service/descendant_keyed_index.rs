//! Subtree-sharded `DescKeyCache` management, lazy ancestor/owner materialization, and CSR posting recording.

use super::super::types::{
    BuildBucketLink, BuildMultiHead, BuildOpenFrame, CachedAncNode, CachedDescNode, DescBucketRef,
    DescKeyCache, DescKeyIndex, EdgeShardList, HashedKey, KeyHash, NO_ANC_PARENT, NO_BY_START,
    NO_OWNER_IDX, OwnerInterval, ShardRef, StopScopeKey,
};
use super::descendant_keyed::BuildSweepSpec;
use super::descendant_keyed::euler::{
    CoverPos, OwnerLookup, find_covering_shard, is_ancestor_node, lookup_owner_in_slot,
};
use crate::direct_match::concepts::vm_ir::schema::{DescAncDepth, EdgeId};
use crate::direct_match::schema::internal::AncCountQuery;
use crate::direct_walk::schema::AncestorFrame;
use rustc_hash::FxHashMap;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_tree::schema::NodeFacts;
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

/// Result of looking up `(edge, owner_node)` in `DescKeyCache`'s disjoint subtree shards.
#[derive(Clone, Copy)]
pub(super) enum ShardLookup {
    /// Owner is covered by an existing non-empty shard with resolved interval and metadata.
    Hit(ShardHit),
    /// Owner is covered by an existing shard and proven to contain zero matching candidates.
    Empty,
    /// Owner is not covered by any existing shard; caller should check needles and call `alloc_shard`.
    Miss,
}

/// Construct an empty sparse subtree-sharded `DescKeyIndex` slot (zero heap allocations).
fn empty_desc_index<Node>() -> DescKeyIndex<Node> {
    DescKeyIndex {
        root_exit: 0,
        cands: Vec::new(),
        anc_pool: Vec::new(),
        owners: Vec::new(),
        owners_by_start: Vec::new(),
        owners_monotonic: Flag::Raised,
        cand_abs_anc_counts: Vec::new(),
        owner_abs_anc_counts: Vec::new(),
        buckets: FxHashMap::default(),
        bucket_preorder: Vec::new(),
        bucket_by_start: Vec::new(),
        build_gen: 0,
        build_depth: 0,
    }
}

/// Scoped helper truncating a reusable `Vec` back to a watermark.
struct BoundedRewind<'a, T>(&'a mut Vec<T>);

impl<T> BoundedRewind<'_, T> {
    /// Truncate the borrowed vector to `base`.
    #[inline]
    fn to(&mut self, base: usize) {
        self.0.truncate(base);
    }
}

impl<Node> DescKeyCache<Node> {
    /// Look up any existing disjoint subtree shard covering `(edge, scope, owner_node)` without mutating state.
    pub(super) fn lookup_existing_shard(
        &self,
        edge: EdgeId,
        scope: StopScopeKey,
        owner_node: Node,
        owner_facts: NodeFacts,
        base_ancestors: &[AncestorFrame<Node>],
        extra_ancestors: &[AncestorFrame<Node>],
    ) -> Result<ShardLookup, WalkError>
    where
        Node: Copy + PartialEq,
    {
        let Some(&edge_idx) = self.slot_lookup.get(&(edge, scope)) else {
            return Ok(ShardLookup::Miss);
        };
        let list = self.edge_lists.get(edge_idx).ok_or(WalkError::Library)?;
        let CoverPos::At(pos) = find_covering_shard(&list.shards, owner_facts.span) else {
            return Ok(ShardLookup::Miss);
        };
        let shard = list.shards.get(pos).copied().ok_or(WalkError::Library)?;
        let dslot = usize::try_from(shard.slot_idx)
            .ok()
            .ok_or(WalkError::Library)?;
        let idx_slot = self.slots.get(dslot).ok_or(WalkError::Library)?;
        if idx_slot.build_depth != 0 {
            return Err(WalkError::Library);
        }
        if owner_node == shard.root_node {
            if idx_slot.cands.is_empty() {
                return Ok(ShardLookup::Empty);
            }
            let root_owner = idx_slot.owners.first().copied().ok_or(WalkError::Library)?;
            let owner_abs_off = usize::try_from(root_owner.abs_off)
                .ok()
                .ok_or(WalkError::Library)?;
            return Ok(ShardLookup::Hit(ShardHit {
                dslot,
                build_gen: idx_slot.build_gen,
                owner_enter: 0,
                owner_exit: idx_slot.root_exit,
                owner_region: root_owner.stop_region,
                owner_abs_off,
            }));
        }
        if let OwnerLookup::Found(owner) =
            lookup_owner_in_slot(idx_slot, owner_node, owner_facts.span.start.0)?
        {
            let owner_abs_off = usize::try_from(owner.abs_off)
                .ok()
                .ok_or(WalkError::Library)?;
            return Ok(ShardLookup::Hit(ShardHit {
                dslot,
                build_gen: idx_slot.build_gen,
                owner_enter: owner.enter,
                owner_exit: owner.exit,
                owner_region: owner.stop_region,
                owner_abs_off,
            }));
        }
        if owner_facts.span != shard.span
            || is_ancestor_node(&shard.root_node, base_ancestors, extra_ancestors) == Flag::Raised
        {
            return Ok(ShardLookup::Empty);
        }
        Ok(ShardLookup::Miss)
    }

    /// Resolve `ShardLookup` for the freshly built shard root `dslot` (empty if no candidates matched).
    pub(super) fn root_shard_lookup(
        &self,
        dslot: usize,
        build_gen: u64,
    ) -> Result<ShardLookup, WalkError>
    where
        Node: Copy,
    {
        let idx_slot = self.slots.get(dslot).ok_or(WalkError::Library)?;
        let Some(&root) = idx_slot.owners.first() else {
            return Ok(ShardLookup::Empty);
        };
        Ok(ShardLookup::Hit(ShardHit {
            dslot,
            build_gen,
            owner_enter: 0,
            owner_exit: idx_slot.root_exit,
            owner_region: root.stop_region,
            owner_abs_off: usize::try_from(root.abs_off)
                .ok()
                .ok_or(WalkError::Library)?,
        }))
    }

    /// Allocate and register a new disjoint subtree shard for `(edge, scope, owner_node)`.
    pub(super) fn alloc_shard(
        &mut self,
        edge: EdgeId,
        scope: StopScopeKey,
        owner_node: Node,
        owner_facts: NodeFacts,
    ) -> Result<Count, WalkError>
    where
        Node: Copy,
    {
        let edge_idx = if let Some(&idx) = self.slot_lookup.get(&(edge, scope)) {
            idx
        } else {
            let idx = self.edge_lists.len();
            self.edge_lists.push(EdgeShardList { shards: Vec::new() });
            self.slot_lookup.extend([((edge, scope), idx)]);
            idx
        };
        let dslot = self.slots.len();
        let dslot_u32 = u32::try_from(dslot).ok().ok_or(WalkError::Library)?;
        self.slots.push(empty_desc_index());
        let list = self
            .edge_lists
            .get_mut(edge_idx)
            .ok_or(WalkError::Library)?;
        list.register(ShardRef {
            root_node: owner_node,
            span: owner_facts.span,
            slot_idx: dslot_u32,
        });
        Ok(Count(dslot))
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
        idx_slot.owners_by_start.clear();
        idx_slot.owners_monotonic = Flag::Raised;
        idx_slot.cand_abs_anc_counts.clear();
        idx_slot.owner_abs_anc_counts.clear();
        idx_slot.buckets.clear();
        idx_slot.bucket_preorder.clear();
        idx_slot.bucket_by_start.clear();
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

    /// Lazily materialize the 8-byte parent-linked `anc_pool` chain referencing recorded `owners`.
    fn materialize_anc_head(
        &mut self,
        cfg: BuildSweepSpec,
        open_len: usize,
    ) -> Result<u32, WalkError> {
        let idx_slot = self.slots.get_mut(cfg.dslot).ok_or(WalkError::Library)?;
        if cfg.track_anc_pool == Flag::Lowered || open_len <= cfg.open_base {
            return Ok(NO_ANC_PARENT);
        }
        if cfg.anc_depth == DescAncDepth::Bounded(1) {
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
        for pos in (cfg.open_base..open_len).rev() {
            let frame = self.build_open_stack.get(pos).ok_or(WalkError::Library)?;
            if frame.anc_pool_idx != NO_ANC_PARENT {
                break;
            }
            first_unmat = pos;
        }
        let mut parent_idx = if first_unmat > cfg.open_base {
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

    /// Lazily record `OwnerInterval` and `owner_abs_anc_counts` for live open ancestors of a candidate.
    fn record_open_owners(&mut self, cfg: BuildSweepSpec, open_len: usize) -> Result<(), WalkError>
    where
        Node: Copy,
    {
        if open_len <= cfg.open_base {
            return Ok(());
        }
        let idx_slot = self.slots.get_mut(cfg.dslot).ok_or(WalkError::Library)?;
        let mut first_unrec = open_len;
        for pos in (cfg.open_base..open_len).rev() {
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
            let abs_off = if cfg.track_counts == Flag::Raised {
                let off_u32 = u32::try_from(idx_slot.owner_abs_anc_counts.len())
                    .ok()
                    .ok_or(WalkError::Library)?;
                let src_lo = usize::try_from(frame.abs_off)
                    .ok()
                    .ok_or(WalkError::Library)?;
                let src_hi = src_lo
                    .checked_add(cfg.query_len)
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
            if let Some(prev) = idx_slot.owners.last()
                && frame.start < prev.start
            {
                idx_slot.owners_monotonic = Flag::Lowered;
            }
            let owner_idx = u32::try_from(idx_slot.owners.len())
                .ok()
                .ok_or(WalkError::Library)?;
            if owner_idx == NO_OWNER_IDX {
                return Err(WalkError::Library);
            }
            idx_slot.owners.push(OwnerInterval {
                node: frame.node,
                kind: frame.kind,
                start: frame.start,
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
        cfg: BuildSweepSpec,
        node: Node,
        start: u32,
        enter: u32,
    ) -> Result<Count, WalkError>
    where
        Node: Copy,
    {
        let open_len = self.build_open_stack.len();
        self.record_open_owners(cfg, open_len)?;
        let anc_head = self.materialize_anc_head(cfg, open_len)?;
        let idx_slot = self.slots.get_mut(cfg.dslot).ok_or(WalkError::Library)?;
        if cfg.track_counts == Flag::Raised {
            let abs_hi = cfg
                .abs_base
                .checked_add(cfg.query_len)
                .ok_or(WalkError::Library)?;
            let running = self
                .build_abs_counts
                .get(cfg.abs_base..abs_hi)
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
                .get_mut(cfg.dslot)
                .ok_or(WalkError::Library)?
                .owners
                .get_mut(oidx)
                .ok_or(WalkError::Library)?;
            owner.exit = exit_enter;
        }
        if cfg.track_counts == Flag::Raised {
            let abs_hi = cfg
                .abs_base
                .checked_add(cfg.query_len)
                .ok_or(WalkError::Library)?;
            let abs_slice = self
                .build_abs_counts
                .get_mut(cfg.abs_base..abs_hi)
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
        let abs_off = if cfg.track_counts == Flag::Raised {
            self.push_frame_abs_snapshot(cfg.abs_base, cfg.query_len)?
        } else {
            0
        };
        let mut pushed = frame;
        let pushed_kind = pushed.kind;
        pushed.abs_off = abs_off;
        self.build_open_stack.push(pushed);
        if cfg.track_counts == Flag::Raised {
            let abs_hi = cfg
                .abs_base
                .checked_add(cfg.query_len)
                .ok_or(WalkError::Library)?;
            let abs_slice = self
                .build_abs_counts
                .get_mut(cfg.abs_base..abs_hi)
                .ok_or(WalkError::Library)?;
            super::cache::anc_counts_add_kind(abs_slice, queries, pushed_kind)?;
        }
        Ok(())
    }

    /// Finalize `root_exit` and secondary start-sorted owner index (only when non-monotonic).
    pub(super) fn seal_owner_index(
        &mut self,
        dslot: usize,
        root_exit: u32,
    ) -> Result<(), WalkError> {
        let idx_slot = self.slots.get_mut(dslot).ok_or(WalkError::Library)?;
        idx_slot.root_exit = root_exit;
        if idx_slot.owners_monotonic == Flag::Raised || idx_slot.owners.len() <= 1 {
            return Ok(());
        }
        let len_u32 = u32::try_from(idx_slot.owners.len())
            .ok()
            .ok_or(WalkError::Library)?;
        idx_slot.owners_by_start.reserve(idx_slot.owners.len());
        idx_slot.owners_by_start.extend(0..len_u32);
        let owners = idx_slot.owners.as_slice();
        idx_slot.owners_by_start.sort_unstable_by_key(|&idx_u32| {
            let start = usize::try_from(idx_u32)
                .ok()
                .and_then(|idx| owners.get(idx))
                .map_or(u32::MAX, |entry| entry.start);
            (start, idx_u32)
        });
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
                        by_start_ord: NO_BY_START,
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
                        by_start_off: NO_BY_START,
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
                        by_start_off: NO_BY_START,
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
        if pending.dslot != dslot {
            return Err(WalkError::Library);
        }
        let cand_idx = if pending.materialized == NO_OWNER_IDX {
            let cfg = BuildSweepSpec {
                dslot: pending.dslot,
                build_gen: 0,
                track_anc_pool: pending.track_anc_pool,
                anc_depth: pending.anc_depth,
                track_anc_frames: Flag::Lowered,
                track_counts: pending.track_counts,
                query_len: pending.query_len,
                has_stops: Flag::Lowered,
                dfs_base: 0,
                open_base: pending.open_base,
                abs_base: pending.abs_base,
                links_base: 0,
                heads_base: 0,
            };
            let idx =
                self.append_materialized_cand(cfg, pending.node, pending.start, pending.enter)?;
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

    /// Truncate `pending_nested` back to `base` while capping peak retained capacity.
    #[inline]
    pub(super) fn truncate_pending_nested(&mut self, base: usize) {
        BoundedRewind(&mut self.pending_nested).to(base);
    }

    /// Truncate `probe_scratch` back to `base` while capping peak retained capacity.
    #[inline]
    pub(super) fn truncate_probe_scratch(&mut self, base: usize) {
        BoundedRewind(&mut self.probe_scratch).to(base);
    }

    /// Truncate `build_frame_abs` back to `len` while capping peak retained capacity.
    #[inline]
    pub(super) fn truncate_frame_abs(&mut self, len: usize) {
        BoundedRewind(&mut self.build_frame_abs).to(len);
    }

    /// Release all re-entrant build-time scratch stacks back to their saved base watermarks.
    pub(super) fn release_build_scratch(&mut self, marks: BuildScratchMarks) {
        BoundedRewind(&mut self.build_dfs_stack).to(marks.dfs);
        BoundedRewind(&mut self.build_open_stack).to(marks.open);
        BoundedRewind(&mut self.build_abs_counts).to(marks.abs_counts);
        BoundedRewind(&mut self.build_frame_abs).to(marks.frame_abs);
        BoundedRewind(&mut self.build_links).to(marks.links);
        BoundedRewind(&mut self.build_multi_heads).to(marks.heads);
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
