//! Worker-local scratch construction, capacity-capped clearing, and descendant cache initialization.

use super::super::constants::{
    FIELD_COUNTS_RETAIN_CAP, MEMO_RETAIN_CAP, SCRATCH_RETAIN_CAP, SIBLING_BUCKETS_RETAIN_CAP,
};
use super::super::schema::{BuildDepth, BuildGen, TupleKeyBuf, WorkSteps};
use super::super::types::{DescKeyCache, MatcherWorkerScratch};
use rustc_hash::{FxBuildHasher, FxHashMap};
use ryo_language::walk::concepts::syntax_tree::schema::SyntaxTokenList;
use std::array;
use std::mem;

/// Construct an empty `MatcherWorkerScratch` with zero eager heap allocations.
pub(super) fn new_worker_scratch() -> MatcherWorkerScratch {
    MatcherWorkerScratch {
        root_tokens: SyntaxTokenList(Vec::new()),
        toks_buf: SyntaxTokenList(Vec::new()),
        field_counts: FxHashMap::with_hasher(FxBuildHasher),
        snap_ends: Vec::new(),
        key_stack: Vec::new(),
        anc_pool: Vec::new(),
        anc_query_counts: Vec::new(),
        anc_query_save: Vec::new(),
        tuple_buf: TupleKeyBuf(Vec::new()),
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

/// Construct an empty zero-allocation `DescKeyCache` without touching worker scratch pools.
pub(super) fn empty_desc_index<Node>() -> DescKeyCache<Node> {
    DescKeyCache {
        slots: Vec::new(),
        free_slots: Vec::new(),
        recycled_slots: Vec::new(),
        edge_lists: Vec::new(),
        recycled_edge_lists: Vec::new(),
        slot_lookup: FxHashMap::with_hasher(FxBuildHasher),
        stop_nodes: Vec::new(),
        stop_node_lookup: FxHashMap::with_hasher(FxBuildHasher),
        stop_caches: Vec::new(),
        recycled_stop_vecs: Vec::new(),
        stop_cache_lookup: FxHashMap::with_hasher(FxBuildHasher),
        build_dfs_stack: Vec::new(),
        build_open_stack: Vec::new(),
        build_abs_counts: Vec::new(),
        build_frame_abs: Vec::new(),
        build_links: Vec::new(),
        build_multi_heads: Vec::new(),
        pending_nested: Vec::new(),
        next_gen: BuildGen(0),
        active_pinned: BuildDepth(0),
        peak_pinned: BuildDepth(0),
        probe_visits: WorkSteps(0),
        probe_work_steps: WorkSteps(0),
        anc_walk_steps: WorkSteps(0),
        total_built_cands: WorkSteps(0),
        owner_lookup_steps: WorkSteps(0),
        shard_register_steps: WorkSteps(0),
        stop_resolve_steps: WorkSteps(0),
    }
}

impl MatcherWorkerScratch {
    /// Clear and capacity-cap only the 4 lexical scratch vectors reclaimed by `MatcherLexicalSessionService`.
    pub(super) fn clear_and_cap_lexical_vectors(&mut self) {
        self.root_tokens.0.clear();
        if self.root_tokens.0.capacity() > SCRATCH_RETAIN_CAP {
            self.root_tokens.0.shrink_to(SCRATCH_RETAIN_CAP);
        }
        self.toks_buf.0.clear();
        if self.toks_buf.0.capacity() > SCRATCH_RETAIN_CAP {
            self.toks_buf.0.shrink_to(SCRATCH_RETAIN_CAP);
        }
        self.snap_ends.clear();
        if self.snap_ends.capacity() > SCRATCH_RETAIN_CAP {
            self.snap_ends.shrink_to(SCRATCH_RETAIN_CAP);
        }
        self.tuple_buf.0.clear();
        if self.tuple_buf.0.capacity() > SCRATCH_RETAIN_CAP {
            self.tuple_buf.0.shrink_to(SCRATCH_RETAIN_CAP);
        }
    }

    /// Clear and capacity-cap all reusable scratch vectors retained across files.
    pub(super) fn clear_and_cap_vectors(&mut self) {
        self.root_tokens.0.clear();
        if self.root_tokens.0.capacity() > SCRATCH_RETAIN_CAP {
            self.root_tokens.0.shrink_to(SCRATCH_RETAIN_CAP);
        }
        self.toks_buf.0.clear();
        if self.toks_buf.0.capacity() > SCRATCH_RETAIN_CAP {
            self.toks_buf.0.shrink_to(SCRATCH_RETAIN_CAP);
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
        self.tuple_buf.0.clear();
        if self.tuple_buf.0.capacity() > SCRATCH_RETAIN_CAP {
            self.tuple_buf.0.shrink_to(SCRATCH_RETAIN_CAP);
        }
        for entries in &mut self.sibling_bucket_entries {
            entries.clear();
            if entries.capacity() > SCRATCH_RETAIN_CAP {
                entries.shrink_to(SCRATCH_RETAIN_CAP);
            }
        }
        self.sibling_build_links.clear();
        if self.sibling_build_links.capacity() > SCRATCH_RETAIN_CAP {
            self.sibling_build_links.shrink_to(SCRATCH_RETAIN_CAP);
        }
        self.sibling_build_heads.clear();
        if self.sibling_build_heads.capacity() > SCRATCH_RETAIN_CAP {
            self.sibling_build_heads.shrink_to(SCRATCH_RETAIN_CAP);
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
    }

    /// Clear and capacity-cap all reusable scratch hash maps retained across files.
    pub(super) fn clear_and_cap_maps(&mut self) {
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

    /// Move pre-allocated descendant-keyed scratch buffers out of `self` into a fresh `DescKeyCache`.
    pub(super) fn take_desc_index<Node>(&mut self) -> DescKeyCache<Node> {
        let mut slot_lookup = FxHashMap::with_hasher(FxBuildHasher);
        mem::swap(&mut slot_lookup, &mut self.desc_slot_lookup);
        let mut stop_node_lookup = FxHashMap::with_hasher(FxBuildHasher);
        mem::swap(&mut stop_node_lookup, &mut self.desc_stop_node_lookup);
        let mut stop_cache_lookup = FxHashMap::with_hasher(FxBuildHasher);
        mem::swap(&mut stop_cache_lookup, &mut self.desc_stop_cache_lookup);
        DescKeyCache {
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
            next_gen: BuildGen(0),
            active_pinned: BuildDepth(0),
            peak_pinned: BuildDepth(0),
            probe_visits: WorkSteps(0),
            probe_work_steps: WorkSteps(0),
            anc_walk_steps: WorkSteps(0),
            total_built_cands: WorkSteps(0),
            owner_lookup_steps: WorkSteps(0),
            shard_register_steps: WorkSteps(0),
            stop_resolve_steps: WorkSteps(0),
        }
    }
}
