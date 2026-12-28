//! Subtree-sharded `skip_mask`-pruned per-`EdgeId` descendant hash cache and snapshot watermark types.

use super::RootNode;
use crate::direct_match::concepts::vm_ir::schema::{DescAncDepth, EdgeId};
use rustc_hash::FxHashMap;
use ryo_language::{ByteSpan, Count, Flag, KindBits, Offset};
use std::collections::BTreeMap;

/// Dense per-session structural identifier for a concrete stop AST node (distinguishes same-span stops).
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(in super::super) struct StopNodeId(
    /// Index into `DescKeyCache::stop_nodes`.
    pub(in super::super) u32,
);

/// Structural stop-boundary scope isolating disjoint subtree shards from crossing `spec.stops`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(in super::super) enum StopScopeKey {
    /// Shared scope used when `spec.stops` is empty or `owner` itself is a stop kind.
    WholeFile,
    /// Top-level scope outside any enclosing `spec.stops` ancestor.
    TopLevel,
    /// Scope isolated strictly inside one concrete enclosing `spec.stops` ancestor node.
    InsideStop(StopNodeId),
}

/// Depth-disambiguated structural hash key for O(1) owner, shard-root, and stop-node lookup.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(in super::super) struct OwnerKey {
    /// Inclusive UTF-8 start byte offset.
    pub(in super::super) start: Offset,
    /// Exclusive UTF-8 end byte offset.
    pub(in super::super) end: Offset,
    /// Vocabulary kind code.
    pub(in super::super) kind: KindBits,
    /// Exact tree depth (`base_ancestors.len() + extra_ancestors.len()`), separating nested same-span nodes.
    pub(in super::super) depth: u32,
}

/// Sentinel parent index indicating the root of a parent-linked ancestor chain in `DescKeyIndex::anc_pool`.
pub(in super::super) const NO_ANC_PARENT: u32 = u32::MAX;

/// Sentinel stop-region identifier indicating no proper ancestor matches `spec.stops`.
pub(in super::super) const NO_STOP_REGION: u32 = u32::MAX;

/// Sentinel `mst_off` offset indicating bucket `preorder` is already start-monotonic.
pub(in super::super) const NO_MST_OFFSET: u32 = u32::MAX;

/// Sentinel owner/entry index indicating absence or end of an intrusive hash collision chain.
pub(in super::super) const NO_OWNER_IDX: u32 = u32::MAX;

/// Explicit iterative DFS step for single-pass `skip_mask`-pruned subtree indexing.
#[derive(Clone, Copy)]
pub(in super::super) enum DescDfsStep<Node> {
    /// Enter `node` during subtree sweep.
    Enter(Node),
    /// Leave the top open ancestor frame on `build_open_stack` and patch its `exit` ordinal.
    Leave,
}

/// One compact 8-byte parent-linked ancestor entry in `DescKeyIndex::anc_pool`.
#[derive(Clone, Copy)]
pub(in super::super) struct CachedAncNode {
    /// Index into `DescKeyIndex::owners` supplying `node`, `kind`, and `enter`.
    pub(in super::super) owner_idx: u32,
    /// Parent entry index in `DescKeyIndex::anc_pool`, or `NO_ANC_PARENT` at chain root.
    pub(in super::super) parent: u32,
}

/// One compact candidate descendant AST entry stored in a `DescKeyIndex` shard.
#[derive(Clone, Copy)]
pub(in super::super) struct CachedDescNode<Node> {
    /// Matched descendant AST node handle (full `NodeFacts` fetched on hit via `tree.node(node)`).
    pub(in super::super) node: Node,
    /// Cached `span.start.0` byte offset for zero-indirection binary search.
    pub(in super::super) start: u32,
    /// Shard-local grammar preorder `enter` ordinal (`owner_enter < enter < owner_exit`).
    pub(in super::super) enter: u32,
    /// Head index into `DescKeyIndex::anc_pool` (`NO_ANC_PARENT` when `AncScope::None`).
    pub(in super::super) anc_head: u32,
}

/// Recorded interior ancestor inside a shard that contains at least one matching candidate.
#[derive(Clone, Copy)]
pub(in super::super) struct OwnerInterval<Node> {
    /// Interior AST node handle.
    pub(in super::super) node: Node,
    /// Vocabulary kind of `node` (used for ancestor frame reconstruction without duplicating `Node`).
    pub(in super::super) kind: KindBits,
    /// Next owner index sharing the same `OwnerKey`, or `NO_OWNER_IDX` at chain tail.
    pub(in super::super) next_same_key: u32,
    /// Shard-local preorder `enter` ordinal.
    pub(in super::super) enter: u32,
    /// Exclusive shard-local preorder `exit` ordinal.
    pub(in super::super) exit: u32,
    /// Stop-region identifier applicable to direct descendants of this owner (`NO_STOP_REGION` if none).
    pub(in super::super) stop_region: u32,
    /// Start offset in `DescKeyIndex::owner_abs_anc_counts` (0 when `anc_count_queries` is empty).
    pub(in super::super) abs_off: u32,
}

/// Interned stop-boundary node entry distinguishing distinct same-span stop nodes by exact `Node` equality.
#[derive(Clone, Copy)]
pub(in super::super) struct StopNodeEntry<Node> {
    /// Concrete stop AST node handle.
    pub(in super::super) node: Node,
    /// Next stop entry sharing the same `OwnerKey`, or `NO_OWNER_IDX` at chain tail.
    pub(in super::super) next_same_key: u32,
}

/// Incremental per-`EdgeId` ancestor-path cache avoiding Θ(D²) stop scans across nested non-stop owners.
pub(in super::super) struct StopPathCache<Node> {
    /// Cached ancestor node path from root down to the most recently queried depth.
    pub(in super::super) path: Vec<Node>,
    /// Strictly increasing `(depth, StopNodeId)` entries for stop ancestors present on `path`.
    pub(in super::super) stops: Vec<(usize, StopNodeId)>,
}

/// Registered subtree shard descriptor stored per `(EdgeId, StopScopeKey)` in `EdgeShardList::entries`.
#[derive(Clone, Copy)]
pub(in super::super) struct ShardEntry<Node> {
    /// Root AST node of this indexed subtree shard.
    pub(in super::super) root_node: Node,
    /// Byte span of `root_node`.
    pub(in super::super) root_span: ByteSpan,
    /// Structural tree depth of `root_node` (`base_ancestors.len() + extra_ancestors.len()`).
    pub(in super::super) root_depth: u32,
    /// Immediate structural parent of `root_node` (`RootNode::Unset` at depth 0).
    pub(in super::super) parent_node: RootNode<Node>,
    /// Index into `DescKeyCache::slots`.
    pub(in super::super) slot_idx: u32,
    /// Geometric upward-escalation exponent (`0` for initial build, incremented on ancestor expansion).
    pub(in super::super) expansion_exp: u8,
    /// Next entry sharing the same `OwnerKey`, or `NO_OWNER_IDX` at chain tail.
    pub(in super::super) next_same_key: u32,
    /// Raised while this shard owns `slots[slot_idx]`; lowered once superseded and reclaimed.
    pub(in super::super) active: Flag,
}

/// Inline storage for the first registered shard entry (zero heap allocations in the common
/// single-shard `(EdgeId, StopScopeKey)` case).
#[derive(Clone, Copy)]
pub(in super::super) enum FirstShardEntry<Node> {
    /// No shard has been registered in this list yet.
    Empty,
    /// Exactly one shard is registered and stored inline at logical entry index `0`.
    Inline {
        /// Structural key of entry `0`.
        key: OwnerKey,
        /// Descriptor of entry `0`.
        entry: ShardEntry<Node>,
    },
    /// Two or more shards have been registered; all entries live in `entries`, `root_to_entry`, and `depth_counts`.
    Spilled,
}

/// Structural O(1) shard registry belonging to one `(EdgeId, StopScopeKey)`.
pub(in super::super) struct EdgeShardList<Node> {
    /// Inline storage for the first shard entry before spilling to heap-backed collections.
    pub(in super::super) first: FirstShardEntry<Node>,
    /// Flat slab of registered shard entries once spilled (`>= 2` entries).
    pub(in super::super) entries: Vec<ShardEntry<Node>>,
    /// O(1) lookup from shard root `OwnerKey` to head index in `entries` (populated once spilled).
    pub(in super::super) root_to_entry: FxHashMap<OwnerKey, u32>,
    /// Active shard counts keyed by `root_depth` for O(1) shallower-depth checks (populated once spilled).
    pub(in super::super) depth_counts: BTreeMap<u32, u32>,
    /// Most recently hit or registered active entry index (`NO_OWNER_IDX` if none).
    pub(in super::super) last_hit_entry: u32,
    /// Most recently built active entry index (`NO_OWNER_IDX` if none), used for O(1) expansion detection.
    pub(in super::super) last_built_entry: u32,
    /// Total currently active shards in this list.
    pub(in super::super) active_count: u32,
}

/// Compact 16-byte hash bucket descriptor inside a `DescKeyIndex` shard (zero per-bucket `Vec`).
#[derive(Clone, Copy)]
pub(in super::super) enum DescBucketRef {
    /// Exactly one candidate index in `DescKeyIndex::cands`.
    One(Count),
    /// Multiple candidate indices stored contiguously in `DescKeyIndex::bucket_preorder[start..start + len]`.
    /// While `build_desc_index` is actively sweeping, `start` indexes into `DescKeyCache::build_multi_heads`.
    Span {
        /// Start offset in `bucket_preorder` (or `build_multi_heads` index during active build).
        start: u32,
        /// Number of candidate indices in this bucket.
        len: u32,
        /// Start offset in `bucket_mst_starts`, or `NO_MST_OFFSET` when `preorder` is start-monotonic.
        mst_off: u32,
    },
}

/// Build-time posting entry recording one multi-bucket candidate in exact ascending grammar preorder.
#[derive(Clone, Copy)]
pub(in super::super) struct BuildBucketLink {
    /// Index into `DescKeyCache::build_multi_heads`.
    pub(in super::super) head_idx: u32,
    /// Candidate index in `DescKeyIndex::cands`.
    pub(in super::super) cand_idx: u32,
}

/// Build-time header tracking one multi-entry `(KeyHash, stop_region)` bucket before CSR sealing.
#[derive(Clone, Copy)]
pub(in super::super) struct BuildMultiHead {
    /// Bucket key `(KeyHash, stop_region)`.
    pub(in super::super) key: (super::KeyHash, u32),
    /// Total distinct candidates in this bucket.
    pub(in super::super) len: u32,
    /// Most recently appended candidate index for O(1) deduplication.
    pub(in super::super) last_cand: u32,
    /// Assigned CSR write cursor in `bucket_preorder` during sealing.
    pub(in super::super) write_pos: u32,
    /// Number of entries written during Pass 2 sealing (used to detect monotonicity).
    pub(in super::super) written: u32,
    /// Previous candidate start offset observed while sealing this bucket.
    pub(in super::super) prev_start: u32,
    /// Raised if candidate starts in this bucket are non-monotonic.
    pub(in super::super) non_monotonic: Flag,
}

/// Active open ancestor frame pushed onto `DescKeyCache::build_open_stack` during `build_desc_index`.
#[derive(Clone, Copy)]
pub(in super::super) struct BuildOpenFrame<Node> {
    /// AST node handle for this open ancestor.
    pub(in super::super) node: Node,
    /// Cached `span.start` byte offset of this ancestor.
    pub(in super::super) start: Offset,
    /// Cached `span.end` byte offset of this ancestor.
    pub(in super::super) end: Offset,
    /// Structural tree depth of this open ancestor.
    pub(in super::super) depth: u32,
    /// Shard-local preorder `enter` ordinal of this ancestor.
    pub(in super::super) enter: u32,
    /// Kind of this ancestor node.
    pub(in super::super) kind: KindBits,
    /// Lazily assigned index in `DescKeyIndex::anc_pool` (`NO_ANC_PARENT` until materialized).
    pub(in super::super) anc_pool_idx: u32,
    /// Stop-region identifier applicable to descendants inside this ancestor.
    pub(in super::super) child_stop: u32,
    /// Previous stop-region identifier restored when leaving this ancestor.
    pub(in super::super) prev_stop: u32,
    /// Lazily assigned index in `DescKeyIndex::owners` (`NO_OWNER_IDX` until a descendant matches).
    pub(in super::super) owner_idx: u32,
    /// Start offset of this ancestor's proper-ancestor counts in `DescKeyCache::build_frame_abs`.
    pub(in super::super) abs_off: u32,
}

/// Minimal materialization state needed to append a matched candidate and its open owners into `slots[dslot]`.
#[derive(Clone, Copy)]
pub(in super::super) struct CandMatSpec {
    /// Target slot index in `DescKeyCache::slots`.
    pub(in super::super) dslot: usize,
    /// Raised when `anc_pool` chains must be materialized lazily for matching candidates.
    pub(in super::super) track_anc_pool: Flag,
    /// Depth bound for `anc_pool` materialization.
    pub(in super::super) anc_depth: DescAncDepth,
    /// Raised when `anc_count_queries` is non-empty.
    pub(in super::super) track_counts: Flag,
    /// Length of `anc_count_queries`.
    pub(in super::super) query_len: usize,
    /// Base watermark in `build_open_stack`.
    pub(in super::super) open_base: usize,
    /// Base watermark in `build_abs_counts`.
    pub(in super::super) abs_base: usize,
}

/// Pending `KeyedNested` descendant candidate awaiting its first `EndFrame::CollectKeys` hit.
#[derive(Clone, Copy)]
pub(in super::super) struct PendingNestedCand<Node> {
    /// Exact candidate materialization specification (zero dummy fields).
    pub(in super::super) mat: CandMatSpec,
    /// Matched descendant AST node handle.
    pub(in super::super) node: Node,
    /// Cached `span.start.0` byte offset.
    pub(in super::super) start: u32,
    /// Shard-local preorder `enter` ordinal.
    pub(in super::super) enter: u32,
    /// Materialized index in `DescKeyIndex::cands`, or `NO_OWNER_IDX` until first key hit.
    pub(in super::super) materialized: u32,
}

/// One sparse, flat subtree-sharded `DescKeyIndex` slot (zero full-file Euler tour, zero per-bucket `Vec`).
pub(in super::super) struct DescKeyIndex<Node> {
    /// Exclusive preorder exit ordinal of this shard's root subtree.
    pub(in super::super) root_exit: u32,
    /// Grammar-preorder list of matching candidate nodes in this shard.
    pub(in super::super) cands: Vec<CachedDescNode<Node>>,
    /// Lazily materialized 8-byte parent-linked ancestor frames referencing `owners`.
    pub(in super::super) anc_pool: Vec<CachedAncNode>,
    /// Preorder list of interior ancestor owners in this shard that contain >= 1 matching candidate.
    pub(in super::super) owners: Vec<OwnerInterval<Node>>,
    /// O(1) structural owner lookup mapping `OwnerKey` to head index in `owners`.
    pub(in super::super) owner_lookup: FxHashMap<OwnerKey, u32>,
    /// Flat absolute `AncCountQuery` counts for real candidates only (`cands.len() * query_len`).
    pub(in super::super) cand_abs_anc_counts: Vec<u32>,
    /// Flat absolute `AncCountQuery` counts for recorded ancestor owners (`owners.len() * query_len`).
    pub(in super::super) owner_abs_anc_counts: Vec<u32>,
    /// Hash buckets keyed by `(KeyHash, stop_region)` storing compact 16-byte `DescBucketRef`s.
    pub(in super::super) buckets: FxHashMap<(super::KeyHash, u32), DescBucketRef>,
    /// Single flat CSR backing array for all multi-entry buckets in exact grammar preorder.
    pub(in super::super) bucket_preorder: Vec<Count>,
    /// Flat bottom-up Merge-Sort Tree `start` levels (`1..levels`) ONLY for non-monotonic buckets.
    pub(in super::super) bucket_mst_starts: Vec<u32>,
    /// Monotonic build generation incremented whenever this slot is populated.
    pub(in super::super) build_gen: u64,
    /// Active `build_desc_index` nesting depth pinning this slot.
    pub(in super::super) build_depth: u16,
}

/// Lifetime-free buffers recycled across files from `DescKeyIndex` slots.
pub(in super::super) struct RecycledDescSlot {
    /// Recycled `anc_pool` buffer.
    pub(in super::super) anc_pool: Vec<CachedAncNode>,
    /// Recycled `owner_lookup` map.
    pub(in super::super) owner_lookup: FxHashMap<OwnerKey, u32>,
    /// Recycled `cand_abs_anc_counts` buffer.
    pub(in super::super) cand_abs_anc_counts: Vec<u32>,
    /// Recycled `owner_abs_anc_counts` buffer.
    pub(in super::super) owner_abs_anc_counts: Vec<u32>,
    /// Recycled `buckets` map.
    pub(in super::super) buckets: FxHashMap<(super::KeyHash, u32), DescBucketRef>,
    /// Recycled `bucket_preorder` buffer.
    pub(in super::super) bucket_preorder: Vec<Count>,
    /// Recycled `bucket_mst_starts` buffer.
    pub(in super::super) bucket_mst_starts: Vec<u32>,
}

/// Lifetime-free maps recycled across files from `EdgeShardList` entries.
pub(in super::super) struct RecycledEdgeList {
    /// Recycled `root_to_entry` map.
    pub(in super::super) root_to_entry: FxHashMap<OwnerKey, u32>,
    /// Recycled `depth_counts` map.
    pub(in super::super) depth_counts: BTreeMap<u32, u32>,
}

/// Subtree-sharded per-`EdgeId` descendant key hash index cache owned by `MatcherState`.
pub(in super::super) struct DescKeyCache<Node> {
    /// Built subtree-sharded descendant hash index slots.
    pub(in super::super) slots: Vec<DescKeyIndex<Node>>,
    /// Reclaimed unpinned slot indices ready for zero-growth reuse on subsequent builds.
    pub(in super::super) free_slots: Vec<usize>,
    /// Recycled lifetime-free slot buffers carried across files from `MatcherWorkerScratch`.
    pub(in super::super) recycled_slots: Vec<RecycledDescSlot>,
    /// Per-`(EdgeId, StopScopeKey)` structural shard registries indexed via `slot_lookup`.
    pub(in super::super) edge_lists: Vec<EdgeShardList<Node>>,
    /// Recycled lifetime-free `EdgeShardList` maps carried across files from `MatcherWorkerScratch`.
    pub(in super::super) recycled_edge_lists: Vec<RecycledEdgeList>,
    /// O(1) lookup from `(EdgeId, StopScopeKey)` to its `EdgeShardList` index in `edge_lists`.
    pub(in super::super) slot_lookup: FxHashMap<(EdgeId, StopScopeKey), usize>,
    /// Interned stop-boundary nodes distinguishing same-span distinct stop AST nodes.
    pub(in super::super) stop_nodes: Vec<StopNodeEntry<Node>>,
    /// O(1) lookup from `OwnerKey` to head index in `stop_nodes`.
    pub(in super::super) stop_node_lookup: FxHashMap<OwnerKey, u32>,
    /// Per-`EdgeId` incremental ancestor-path stop caches indexed via `stop_cache_lookup`.
    pub(in super::super) stop_caches: Vec<StopPathCache<Node>>,
    /// Recycled lifetime-free `StopPathCache::stops` buffers carried across files.
    pub(in super::super) recycled_stop_vecs: Vec<Vec<(usize, StopNodeId)>>,
    /// O(1) lookup from `EdgeId` to its `StopPathCache` index in `stop_caches`.
    pub(in super::super) stop_cache_lookup: FxHashMap<EdgeId, usize>,
    /// Re-entrant build-time iterative DFS stack across nested `build_desc_index`.
    pub(in super::super) build_dfs_stack: Vec<DescDfsStep<Node>>,
    /// Re-entrant build-time scratch stack of open ancestor frames across nested `build_desc_index`.
    pub(in super::super) build_open_stack: Vec<BuildOpenFrame<Node>>,
    /// Re-entrant build-time running `abs_counts` stack across nested `build_desc_index`.
    pub(in super::super) build_abs_counts: Vec<u32>,
    /// Re-entrant build-time per-open-frame proper-ancestor count snapshots across nested builds.
    pub(in super::super) build_frame_abs: Vec<u32>,
    /// Re-entrant build-time posting links for multi-entry buckets prior to CSR sealing.
    pub(in super::super) build_links: Vec<BuildBucketLink>,
    /// Re-entrant build-time multi-entry bucket headers prior to CSR sealing.
    pub(in super::super) build_multi_heads: Vec<BuildMultiHead>,
    /// Re-entrant stack of pending `KeyedNested` candidates awaiting lazy materialization on key hit.
    pub(in super::super) pending_nested: Vec<PendingNestedCand<Node>>,
    /// Monotonic build generation counter assigned when any slot is populated.
    pub(in super::super) next_gen: u64,
    /// Number of slots currently pinned (`build_depth > 0`).
    pub(in super::super) active_pinned: u16,
    /// Peak simultaneously pinned slots observed during this per-file session.
    pub(in super::super) peak_pinned: u16,
    /// Total candidate entries inspected during keyed descendant bucket probes in this session.
    pub(in super::super) probe_visits: u64,
    /// Total cursor work steps (binary searches, Merge-Sort Tree nodes, and candidate pops) in this session.
    pub(in super::super) probe_work_steps: u64,
    /// Total `anc_pool` parent links traversed during keyed descendant ancestor restoration.
    pub(in super::super) anc_walk_steps: u64,
    /// Total candidate entries materialized across all shard builds in this session (R6.10 proof).
    pub(in super::super) total_built_cands: u64,
    /// Total owner-table probe steps executed across shard lookups (R6.11 equal-start proof).
    pub(in super::super) owner_lookup_steps: u64,
    /// Total shard-registry insertion/lookup steps executed (R6.11 reverse-sibling proof).
    pub(in super::super) shard_register_steps: u64,
    /// Total ancestor frames inspected by incremental stop-scope resolution (R6.11 stop proof).
    pub(in super::super) stop_resolve_steps: u64,
}

/// Collector snapshot end boundary pairing `snap_slots` length with the live `anc_pool` watermark.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in super::super) struct SnapEnd {
    /// Exclusive end index in `MatcherState::snap_slots`.
    pub(in super::super) slots_end: Count,
    /// Exclusive end index in `MatcherState::anc_pool` referenced by snapshots up to this point.
    pub(in super::super) anc_end: Count,
}
