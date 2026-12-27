//! Subtree-sharded `skip_mask`-pruned per-`EdgeId` descendant hash cache and snapshot watermark types.

use crate::direct_match::concepts::vm_ir::schema::{DescAncDepth, EdgeId};
use crate::direct_match::schema::NodeIdentity;
use rustc_hash::FxHashMap;
use ryo_language::{ByteSpan, Count, Flag, KindBits};

/// Structural stop-boundary scope isolating disjoint subtree shards from crossing `spec.stops`.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub(in super::super) enum StopScopeKey {
    /// Shared scope used when `spec.stops` is empty or `owner` itself is a stop kind.
    WholeFile,
    /// Top-level scope outside any enclosing `spec.stops` ancestor.
    TopLevel,
    /// Scope isolated strictly inside the nearest enclosing `spec.stops` ancestor.
    InsideStop(NodeIdentity),
}

/// Sentinel parent index indicating the root of a parent-linked ancestor chain in `DescKeyIndex::anc_pool`.
pub(in super::super) const NO_ANC_PARENT: u32 = u32::MAX;

/// Sentinel stop-region identifier indicating no proper ancestor matches `spec.stops`.
pub(in super::super) const NO_STOP_REGION: u32 = u32::MAX;

/// Sentinel `by_start` offset indicating bucket `preorder` is already start-monotonic.
pub(in super::super) const NO_BY_START: u32 = u32::MAX;

/// Sentinel owner-table index indicating a build open frame has not yet been recorded in `owners`.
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
    /// Cached `span.start.0` byte offset for O(log K) binary search.
    pub(in super::super) start: u32,
    /// Shard-local preorder `enter` ordinal.
    pub(in super::super) enter: u32,
    /// Exclusive shard-local preorder `exit` ordinal.
    pub(in super::super) exit: u32,
    /// Stop-region identifier applicable to direct descendants of this owner (`NO_STOP_REGION` if none).
    pub(in super::super) stop_region: u32,
    /// Start offset in `DescKeyIndex::owner_abs_anc_counts` (0 when `anc_count_queries` is empty).
    pub(in super::super) abs_off: u32,
}

/// Disjoint subtree root descriptor stored per `EdgeId` in `EdgeShardList::shards`.
#[derive(Clone, Copy)]
pub(in super::super) struct ShardRef<Node> {
    /// Root AST node of this indexed subtree shard.
    pub(in super::super) root_node: Node,
    /// Byte span of `root_node`.
    pub(in super::super) span: ByteSpan,
    /// Index into `DescKeyCache::slots`.
    pub(in super::super) slot_idx: u32,
}

/// Sorted list of disjoint indexed subtree shards belonging to one `EdgeId`.
pub(in super::super) struct EdgeShardList<Node> {
    /// Disjoint subtree shards sorted by ascending `span.start`.
    pub(in super::super) shards: Vec<ShardRef<Node>>,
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
        /// Start offset in `bucket_by_start`, or `NO_BY_START` when `preorder` is already start-monotonic.
        by_start_off: u32,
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
    /// Dense ordinal assigned to non-monotonic buckets during Pass 3 sorting (`NO_BY_START` if monotonic).
    pub(in super::super) by_start_ord: u32,
}

/// Active open ancestor frame pushed onto `DescKeyCache::build_open_stack` during `build_desc_index`.
#[derive(Clone, Copy)]
pub(in super::super) struct BuildOpenFrame<Node> {
    /// AST node handle for this open ancestor.
    pub(in super::super) node: Node,
    /// Cached `span.start.0` byte offset of this ancestor.
    pub(in super::super) start: u32,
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

/// Pending `KeyedNested` descendant candidate awaiting its first `EndFrame::CollectKeys` hit.
#[derive(Clone, Copy)]
pub(in super::super) struct PendingNestedCand<Node> {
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
    /// Secondary owner indices sorted by `start` ONLY when `owners_monotonic == Flag::Lowered`.
    pub(in super::super) owners_by_start: Vec<u32>,
    /// Raised when `owners[i].start` is monotonically non-decreasing in preorder.
    pub(in super::super) owners_monotonic: Flag,
    /// Flat absolute `AncCountQuery` counts for real candidates only (`cands.len() * query_len`).
    pub(in super::super) cand_abs_anc_counts: Vec<u32>,
    /// Flat absolute `AncCountQuery` counts for recorded ancestor owners (`owners.len() * query_len`).
    pub(in super::super) owner_abs_anc_counts: Vec<u32>,
    /// Hash buckets keyed by `(KeyHash, stop_region)` storing compact 16-byte `DescBucketRef`s.
    pub(in super::super) buckets: FxHashMap<(super::KeyHash, u32), DescBucketRef>,
    /// Single flat CSR backing array for all multi-entry buckets in exact grammar preorder.
    pub(in super::super) bucket_preorder: Vec<Count>,
    /// Secondary flat CSR backing array sorted by `(span.start, cand_idx)` ONLY for non-monotonic buckets.
    pub(in super::super) bucket_by_start: Vec<Count>,
    /// Monotonic build generation incremented whenever this slot is populated.
    pub(in super::super) build_gen: u64,
    /// Active `build_desc_index` nesting depth pinning this slot.
    pub(in super::super) build_depth: u16,
}

/// Subtree-sharded per-`EdgeId` descendant key hash index cache owned by `MatcherState`.
pub(in super::super) struct DescKeyCache<Node> {
    /// Built subtree-sharded descendant hash index slots.
    pub(in super::super) slots: Vec<DescKeyIndex<Node>>,
    /// Per-`EdgeId` sorted disjoint shard lists indexed via `slot_lookup`.
    pub(in super::super) edge_lists: Vec<EdgeShardList<Node>>,
    /// O(1) lookup from `(EdgeId, StopScopeKey)` to its `EdgeShardList` index in `edge_lists`.
    pub(in super::super) slot_lookup: FxHashMap<(EdgeId, StopScopeKey), usize>,
    /// Reusable scratch buffer for non-monotonic ordered span+Euler bucket intersections.
    pub(in super::super) probe_scratch: Vec<Count>,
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
    /// Reusable sorting scratch buffer for rare non-monotonic `bucket_by_start` sealing.
    pub(in super::super) build_by_start_scratch: Vec<(u32, u32, Count)>,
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
    /// Total `anc_pool` parent links traversed during keyed descendant ancestor restoration.
    pub(in super::super) anc_walk_steps: u64,
}

/// Collector snapshot end boundary pairing `snap_slots` length with the live `anc_pool` watermark.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in super::super) struct SnapEnd {
    /// Exclusive end index in `MatcherState::snap_slots`.
    pub(in super::super) slots_end: Count,
    /// Exclusive end index in `MatcherState::anc_pool` referenced by snapshots up to this point.
    pub(in super::super) anc_end: Count,
}
