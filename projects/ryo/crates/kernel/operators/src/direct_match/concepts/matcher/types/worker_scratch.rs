//! Worker-local lifetime-free reusable scratch buffers owned by `MatcherService`.

use super::{
    ActiveKeyFilter, BuildBucketLink, BuildMultiHead, KeyHash, OwnerKey, RecycledDescSlot,
    RecycledEdgeList, SibBuildHead, SibBuildLink, SiblingBucket, SnapEnd, StopNodeId, StopScopeKey,
};
use crate::direct_match::concepts::matcher::constants::{
    DESC_MAP_RETAIN_CAP, FIELD_COUNTS_RETAIN_CAP, MEMO_RETAIN_CAP, SCRATCH_RETAIN_CAP,
    SIBLING_BUCKETS_RETAIN_CAP, SIBLING_INDEX_SLOTS,
};
use crate::direct_match::concepts::vm_ir::schema::EdgeId;
use crate::direct_match::schema::NodeIdentity;
use crate::direct_match::schema::internal::SlotAncCount;
use rustc_hash::{FxBuildHasher, FxHashMap};
use ryo_language::walk::concepts::syntax_tree::schema::SyntaxToken;
use ryo_language::{Count, FieldCode, Flag};
use std::array;
use std::mem;

/// Maximum number of recycled lifetime-free descendant shard slots retained per worker.
const DESC_RECYCLE_SLOTS_CAP: usize = 32;

/// Worker-local lifetime-free reusable buffers persisted across files by `MatcherService`.
pub(in super::super) struct MatcherWorkerScratch {
    /// Cached direct tokens of `root_node`.
    pub(in super::super) root_tokens: Vec<SyntaxToken>,
    /// Reusable scratch buffer for lexical token lists.
    pub(in super::super) toks_buf: Vec<SyntaxToken>,
    /// Reusable per-field child ordinal counter used while populating direct-items slots.
    pub(in super::super) field_counts: FxHashMap<FieldCode, usize>,
    /// End indices into `snap_slots` and pinned `anc_pool` watermarks delimiting captured snapshots.
    pub(in super::super) snap_ends: Vec<SnapEnd>,
    /// Stack of active exact sibling key filters verified at `EndSub`.
    pub(in super::super) key_stack: Vec<ActiveKeyFilter>,
    /// Flat per-root pool of precomputed `SlotAncCount` values referenced by `AncKindsRef`.
    pub(in super::super) anc_pool: Vec<SlotAncCount>,
    /// Live O(1) incremental ancestor counts for each `AncCountQuery` of the active clause.
    pub(in super::super) anc_query_counts: Vec<u32>,
    /// Stack of saved `anc_query_counts` snapshots across axis continuations and DFS walks.
    pub(in super::super) anc_query_save: Vec<u32>,
    /// Reusable encoded tuple key scratch buffer for `CheckTupleSet`.
    pub(in super::super) tuple_buf: Vec<u8>,
    /// Reusable ancestor-probe memo table persisted across files.
    pub(in super::super) anc_probe_memo: FxHashMap<(EdgeId, NodeIdentity), (u32, Flag)>,
    /// Reusable ancestor-chain memo table persisted across files.
    pub(in super::super) anc_chain_memo: FxHashMap<(EdgeId, NodeIdentity), (u32, Flag)>,
    /// Reusable semantic negative-memo table persisted across files.
    pub(in super::super) sem_neg_memo: FxHashMap<(EdgeId, NodeIdentity), u32>,
    /// Reusable hash-bucket tables backing `SiblingKeyCache::slots`.
    pub(in super::super) sibling_buckets: [FxHashMap<KeyHash, SiblingBucket>; SIBLING_INDEX_SLOTS],
    /// Reusable flat CSR entry arrays backing `SiblingKeyCache::slots`.
    pub(in super::super) sibling_bucket_entries: [Vec<Count>; SIBLING_INDEX_SLOTS],
    /// Re-entrant build-time posting links for multi-entry sibling buckets.
    pub(in super::super) sibling_build_links: Vec<SibBuildLink>,
    /// Re-entrant build-time headers for multi-entry sibling buckets.
    pub(in super::super) sibling_build_heads: Vec<SibBuildHead>,
    /// Reclaimed unpinned descendant shard slot indices.
    pub(in super::super) desc_free_slots: Vec<usize>,
    /// Pooled lifetime-free buffers harvested from `DescKeyIndex` slots across files.
    pub(in super::super) desc_recycled_slots: Vec<RecycledDescSlot>,
    /// Pooled lifetime-free maps harvested from `EdgeShardList` entries across files.
    pub(in super::super) desc_recycled_edge_lists: Vec<RecycledEdgeList>,
    /// Pooled lifetime-free `StopPathCache::stops` buffers across files.
    pub(in super::super) desc_recycled_stop_vecs: Vec<Vec<(usize, StopNodeId)>>,
    /// O(1) lookup from `(EdgeId, StopScopeKey)` to `EdgeShardList` index.
    pub(in super::super) desc_slot_lookup: FxHashMap<(EdgeId, StopScopeKey), usize>,
    /// O(1) lookup from `OwnerKey` to head index in `stop_nodes`.
    pub(in super::super) desc_stop_node_lookup: FxHashMap<OwnerKey, u32>,
    /// O(1) lookup from `EdgeId` to `StopPathCache` index.
    pub(in super::super) desc_stop_cache_lookup: FxHashMap<EdgeId, usize>,
    /// Re-entrant build-time running `abs_counts` stack across nested `build_desc_index`.
    pub(in super::super) desc_build_abs_counts: Vec<u32>,
    /// Re-entrant build-time per-open-frame proper-ancestor count snapshots.
    pub(in super::super) desc_build_frame_abs: Vec<u32>,
    /// Re-entrant build-time posting links for multi-entry descendant buckets.
    pub(in super::super) desc_build_links: Vec<BuildBucketLink>,
    /// Re-entrant build-time multi-entry descendant bucket headers.
    pub(in super::super) desc_build_multi_heads: Vec<BuildMultiHead>,
}

impl MatcherWorkerScratch {
    /// Construct empty worker-local scratch with zero eager heap allocations.
    pub(in super::super) fn new() -> Self {
        Self {
            root_tokens: Vec::new(),
            toks_buf: Vec::new(),
            field_counts: FxHashMap::with_hasher(FxBuildHasher),
            snap_ends: Vec::new(),
            key_stack: Vec::new(),
            anc_pool: Vec::new(),
            anc_query_counts: Vec::new(),
            anc_query_save: Vec::new(),
            tuple_buf: Vec::new(),
            anc_probe_memo: FxHashMap::with_hasher(FxBuildHasher),
            anc_chain_memo: FxHashMap::with_hasher(FxBuildHasher),
            sem_neg_memo: FxHashMap::with_hasher(FxBuildHasher),
            sibling_buckets: array::from_fn(|_| FxHashMap::with_hasher(FxBuildHasher)),
            sibling_bucket_entries: array::from_fn(|_| Vec::new()),
            sibling_build_links: Vec::new(),
            sibling_build_heads: Vec::new(),
            desc_free_slots: Vec::new(),
            desc_recycled_slots: Vec::new(),
            desc_recycled_edge_lists: Vec::new(),
            desc_recycled_stop_vecs: Vec::new(),
            desc_slot_lookup: FxHashMap::with_hasher(FxBuildHasher),
            desc_stop_node_lookup: FxHashMap::with_hasher(FxBuildHasher),
            desc_stop_cache_lookup: FxHashMap::with_hasher(FxBuildHasher),
            desc_build_abs_counts: Vec::new(),
            desc_build_frame_abs: Vec::new(),
            desc_build_links: Vec::new(),
            desc_build_multi_heads: Vec::new(),
        }
    }

    /// Clear and capacity-cap all worker-local buffers after returning from a file session.
    fn clear_and_cap_vectors(&mut self) {
        self.root_tokens.clear();
        if self.root_tokens.capacity() > SCRATCH_RETAIN_CAP {
            self.root_tokens.shrink_to(SCRATCH_RETAIN_CAP);
        }
        self.toks_buf.clear();
        if self.toks_buf.capacity() > SCRATCH_RETAIN_CAP {
            self.toks_buf.shrink_to(SCRATCH_RETAIN_CAP);
        }
        self.snap_ends.clear();
        if self.snap_ends.capacity() > SCRATCH_RETAIN_CAP {
            self.snap_ends.shrink_to(SCRATCH_RETAIN_CAP);
        }
        self.key_stack.clear();
        if self.key_stack.capacity() > SCRATCH_RETAIN_CAP {
            self.key_stack.shrink_to(SCRATCH_RETAIN_CAP);
        }
        self.anc_pool.clear();
        if self.anc_pool.capacity() > SCRATCH_RETAIN_CAP {
            self.anc_pool.shrink_to(SCRATCH_RETAIN_CAP);
        }
        self.anc_query_counts.clear();
        if self.anc_query_counts.capacity() > SCRATCH_RETAIN_CAP {
            self.anc_query_counts.shrink_to(SCRATCH_RETAIN_CAP);
        }
        self.anc_query_save.clear();
        if self.anc_query_save.capacity() > SCRATCH_RETAIN_CAP {
            self.anc_query_save.shrink_to(SCRATCH_RETAIN_CAP);
        }
        self.tuple_buf.clear();
        if self.tuple_buf.capacity() > SCRATCH_RETAIN_CAP {
            self.tuple_buf.shrink_to(SCRATCH_RETAIN_CAP);
        }
        self.desc_free_slots.clear();
        if self.desc_free_slots.capacity() > SCRATCH_RETAIN_CAP {
            self.desc_free_slots.shrink_to(SCRATCH_RETAIN_CAP);
        }
        self.desc_build_abs_counts.clear();
        if self.desc_build_abs_counts.capacity() > SCRATCH_RETAIN_CAP {
            self.desc_build_abs_counts.shrink_to(SCRATCH_RETAIN_CAP);
        }
        self.desc_build_frame_abs.clear();
        if self.desc_build_frame_abs.capacity() > SCRATCH_RETAIN_CAP {
            self.desc_build_frame_abs.shrink_to(SCRATCH_RETAIN_CAP);
        }
        self.desc_build_links.clear();
        if self.desc_build_links.capacity() > SCRATCH_RETAIN_CAP {
            self.desc_build_links.shrink_to(SCRATCH_RETAIN_CAP);
        }
        self.desc_build_multi_heads.clear();
        if self.desc_build_multi_heads.capacity() > SCRATCH_RETAIN_CAP {
            self.desc_build_multi_heads.shrink_to(SCRATCH_RETAIN_CAP);
        }
        self.sibling_build_links.clear();
        if self.sibling_build_links.capacity() > SCRATCH_RETAIN_CAP {
            self.sibling_build_links.shrink_to(SCRATCH_RETAIN_CAP);
        }
        self.sibling_build_heads.clear();
        if self.sibling_build_heads.capacity() > SCRATCH_RETAIN_CAP {
            self.sibling_build_heads.shrink_to(SCRATCH_RETAIN_CAP);
        }
        for entries in &mut self.sibling_bucket_entries {
            entries.clear();
            if entries.capacity() > SCRATCH_RETAIN_CAP {
                entries.shrink_to(SCRATCH_RETAIN_CAP);
            }
        }
    }

    /// Clear and capacity-cap all worker-local hash maps after returning from a file session.
    fn clear_and_cap_maps(&mut self) {
        self.field_counts.clear();
        if self.field_counts.capacity() > FIELD_COUNTS_RETAIN_CAP {
            self.field_counts.shrink_to(FIELD_COUNTS_RETAIN_CAP);
        }
        self.anc_probe_memo.clear();
        if self.anc_probe_memo.capacity() > MEMO_RETAIN_CAP {
            self.anc_probe_memo.shrink_to(MEMO_RETAIN_CAP);
        }
        self.anc_chain_memo.clear();
        if self.anc_chain_memo.capacity() > MEMO_RETAIN_CAP {
            self.anc_chain_memo.shrink_to(MEMO_RETAIN_CAP);
        }
        self.sem_neg_memo.clear();
        if self.sem_neg_memo.capacity() > MEMO_RETAIN_CAP {
            self.sem_neg_memo.shrink_to(MEMO_RETAIN_CAP);
        }
        self.desc_slot_lookup.clear();
        if self.desc_slot_lookup.capacity() > MEMO_RETAIN_CAP {
            self.desc_slot_lookup.shrink_to(MEMO_RETAIN_CAP);
        }
        self.desc_stop_node_lookup.clear();
        if self.desc_stop_node_lookup.capacity() > MEMO_RETAIN_CAP {
            self.desc_stop_node_lookup.shrink_to(MEMO_RETAIN_CAP);
        }
        self.desc_stop_cache_lookup.clear();
        if self.desc_stop_cache_lookup.capacity() > MEMO_RETAIN_CAP {
            self.desc_stop_cache_lookup.shrink_to(MEMO_RETAIN_CAP);
        }
        for buckets in &mut self.sibling_buckets {
            buckets.clear();
            if buckets.capacity() > SIBLING_BUCKETS_RETAIN_CAP {
                buckets.shrink_to(SIBLING_BUCKETS_RETAIN_CAP);
            }
        }
    }

    /// Clear, capacity-cap, and harvest lifetime-free descendant cache buffers back into bounded pools.
    fn reclaim_desc_pools<Node>(&mut self, desc_index: &mut super::DescKeyCache<Node>) {
        self.desc_recycled_slots = mem::take(&mut desc_index.recycled_slots);
        for slot in desc_index.slots.drain(..) {
            if self.desc_recycled_slots.len() >= DESC_RECYCLE_SLOTS_CAP {
                break;
            }
            let mut recycled = RecycledDescSlot {
                anc_pool: slot.anc_pool,
                owner_lookup: slot.owner_lookup,
                cand_abs_anc_counts: slot.cand_abs_anc_counts,
                owner_abs_anc_counts: slot.owner_abs_anc_counts,
                buckets: slot.buckets,
                bucket_preorder: slot.bucket_preorder,
                bucket_mst_starts: slot.bucket_mst_starts,
            };
            recycled.anc_pool.clear();
            if recycled.anc_pool.capacity() > SCRATCH_RETAIN_CAP {
                recycled.anc_pool.shrink_to(SCRATCH_RETAIN_CAP);
            }
            recycled.owner_lookup.clear();
            if recycled.owner_lookup.capacity() > DESC_MAP_RETAIN_CAP {
                recycled.owner_lookup.shrink_to(DESC_MAP_RETAIN_CAP);
            }
            recycled.cand_abs_anc_counts.clear();
            if recycled.cand_abs_anc_counts.capacity() > SCRATCH_RETAIN_CAP {
                recycled.cand_abs_anc_counts.shrink_to(SCRATCH_RETAIN_CAP);
            }
            recycled.owner_abs_anc_counts.clear();
            if recycled.owner_abs_anc_counts.capacity() > SCRATCH_RETAIN_CAP {
                recycled.owner_abs_anc_counts.shrink_to(SCRATCH_RETAIN_CAP);
            }
            recycled.buckets.clear();
            if recycled.buckets.capacity() > DESC_MAP_RETAIN_CAP {
                recycled.buckets.shrink_to(DESC_MAP_RETAIN_CAP);
            }
            recycled.bucket_preorder.clear();
            if recycled.bucket_preorder.capacity() > SCRATCH_RETAIN_CAP {
                recycled.bucket_preorder.shrink_to(SCRATCH_RETAIN_CAP);
            }
            recycled.bucket_mst_starts.clear();
            if recycled.bucket_mst_starts.capacity() > SCRATCH_RETAIN_CAP {
                recycled.bucket_mst_starts.shrink_to(SCRATCH_RETAIN_CAP);
            }
            self.desc_recycled_slots.push(recycled);
        }
        self.desc_recycled_edge_lists = mem::take(&mut desc_index.recycled_edge_lists);
        for mut list in desc_index.edge_lists.drain(..) {
            if self.desc_recycled_edge_lists.len() >= DESC_RECYCLE_SLOTS_CAP {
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
            self.desc_recycled_edge_lists.push(RecycledEdgeList {
                root_to_entry: list.root_to_entry,
                depth_counts: list.depth_counts,
            });
        }
        self.desc_recycled_stop_vecs = mem::take(&mut desc_index.recycled_stop_vecs);
        for mut stop_cache in desc_index.stop_caches.drain(..) {
            if self.desc_recycled_stop_vecs.len() >= DESC_RECYCLE_SLOTS_CAP {
                break;
            }
            stop_cache.stops.clear();
            if stop_cache.stops.capacity() > SCRATCH_RETAIN_CAP {
                stop_cache.stops.shrink_to(SCRATCH_RETAIN_CAP);
            }
            self.desc_recycled_stop_vecs.push(stop_cache.stops);
        }
    }

    /// Reclaim lifetime-free buffers from `state` back into `self` with bounded capacity caps.
    pub(in super::super) fn reclaim_from<Node>(&mut self, state: &mut super::MatcherState<Node>) {
        mem::swap(&mut self.root_tokens, &mut state.root_tokens);
        mem::swap(&mut self.toks_buf, &mut state.toks_buf);
        mem::swap(&mut self.field_counts, &mut state.field_counts);
        mem::swap(&mut self.snap_ends, &mut state.snap_ends);
        mem::swap(&mut self.key_stack, &mut state.key_stack);
        mem::swap(&mut self.anc_pool, &mut state.anc_pool);
        mem::swap(&mut self.anc_query_counts, &mut state.anc_query_counts);
        mem::swap(&mut self.anc_query_save, &mut state.anc_query_save);
        mem::swap(&mut self.tuple_buf, &mut state.tuple_buf);
        mem::swap(&mut self.anc_probe_memo, &mut state.anc_probe_memo);
        mem::swap(&mut self.anc_chain_memo, &mut state.anc_chain_memo);
        mem::swap(&mut self.sem_neg_memo, &mut state.sem_neg_memo);
        for ((home, entries), slot) in self
            .sibling_buckets
            .iter_mut()
            .zip(&mut self.sibling_bucket_entries)
            .zip(&mut state.sibling_index.slots)
        {
            mem::swap(home, &mut slot.buckets);
            mem::swap(entries, &mut slot.bucket_entries);
        }
        mem::swap(
            &mut self.sibling_build_links,
            &mut state.sibling_index.build_links,
        );
        mem::swap(
            &mut self.sibling_build_heads,
            &mut state.sibling_index.build_heads,
        );
        mem::swap(&mut self.desc_free_slots, &mut state.desc_index.free_slots);
        mem::swap(
            &mut self.desc_slot_lookup,
            &mut state.desc_index.slot_lookup,
        );
        mem::swap(
            &mut self.desc_stop_node_lookup,
            &mut state.desc_index.stop_node_lookup,
        );
        mem::swap(
            &mut self.desc_stop_cache_lookup,
            &mut state.desc_index.stop_cache_lookup,
        );
        mem::swap(
            &mut self.desc_build_abs_counts,
            &mut state.desc_index.build_abs_counts,
        );
        mem::swap(
            &mut self.desc_build_frame_abs,
            &mut state.desc_index.build_frame_abs,
        );
        mem::swap(
            &mut self.desc_build_links,
            &mut state.desc_index.build_links,
        );
        mem::swap(
            &mut self.desc_build_multi_heads,
            &mut state.desc_index.build_multi_heads,
        );
        self.reclaim_desc_pools(&mut state.desc_index);
        self.clear_and_cap_vectors();
        self.clear_and_cap_maps();
    }

    /// Move pre-allocated descendant-keyed scratch buffers out of `self` into a fresh `DescKeyCache`.
    pub(in super::super) fn take_desc_index<Node>(&mut self) -> super::DescKeyCache<Node> {
        let mut slot_lookup = FxHashMap::with_hasher(FxBuildHasher);
        mem::swap(&mut slot_lookup, &mut self.desc_slot_lookup);
        let mut stop_node_lookup = FxHashMap::with_hasher(FxBuildHasher);
        mem::swap(&mut stop_node_lookup, &mut self.desc_stop_node_lookup);
        let mut stop_cache_lookup = FxHashMap::with_hasher(FxBuildHasher);
        mem::swap(&mut stop_cache_lookup, &mut self.desc_stop_cache_lookup);
        super::DescKeyCache {
            slots: Vec::new(),
            free_slots: mem::take(&mut self.desc_free_slots),
            recycled_slots: mem::take(&mut self.desc_recycled_slots),
            edge_lists: Vec::new(),
            recycled_edge_lists: mem::take(&mut self.desc_recycled_edge_lists),
            slot_lookup,
            stop_nodes: Vec::new(),
            stop_node_lookup,
            stop_caches: Vec::new(),
            recycled_stop_vecs: mem::take(&mut self.desc_recycled_stop_vecs),
            stop_cache_lookup,
            build_dfs_stack: Vec::new(),
            build_open_stack: Vec::new(),
            build_abs_counts: mem::take(&mut self.desc_build_abs_counts),
            build_frame_abs: mem::take(&mut self.desc_build_frame_abs),
            build_links: mem::take(&mut self.desc_build_links),
            build_multi_heads: mem::take(&mut self.desc_build_multi_heads),
            pending_nested: Vec::new(),
            next_gen: 0,
            active_pinned: 0,
            peak_pinned: 0,
            probe_visits: 0,
            probe_work_steps: 0,
            anc_walk_steps: 0,
            total_built_cands: 0,
            owner_lookup_steps: 0,
            shard_register_steps: 0,
            stop_resolve_steps: 0,
        }
    }
}
