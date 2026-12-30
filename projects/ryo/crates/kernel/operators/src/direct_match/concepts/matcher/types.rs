//! Passive data types and reusable per-file scratch buffers for the flat register VM matcher.

use super::constants::{DIRECT_ITEMS_SLOTS, INLINE_SLOTS_CAP, SIBLING_INDEX_SLOTS};
use super::schema::{
    ActiveKeyFilter, AncChainEntry, AncCount, AncDelta, BuildBucketLink, BuildDepth, BuildGen,
    BuildMultiHead, BuildOpenFrame, CachedAncNode, CachedDescNode, CandMatSpec, CollectKeysBase,
    DescBucketKey, DescBucketRef, DescDfsStep, DescWorkItem, EdgeNodeKey, EdgeScopeKey, EndFrame,
    FirstShardEntry, HashedKey, KeyHash, MemoNodeIdx, MemoProbeEntry, MstOffset, OwnerIdx,
    OwnerInterval, OwnerKey, PcPos, PendingNestedCand, PrefixFrame, PrefixHistory, PreorderPos,
    RecycledDescSlot, RecycledEdgeList, RootNode, RootTokenState, ShardCount, ShardEntry,
    SibBuildHead, SibBuildLink, SiblingBucket, SiblingIndexTag, SignificantOrdinalRange,
    SlotsBacking, SnapEnd, StopDepthEntry, StopNodeEntry, StopPathCache, StopRegionId,
    StopScopeKey, ThroughWorkItem, TokenLocation, TreeDepth, TupleKeyBuf, WorkSteps,
};
use crate::direct_match::concepts::matched_hits::schema::MatchedHits;
use crate::direct_match::concepts::program_ir::constants::MAX_VM_REGS;
use crate::direct_match::concepts::program_ir::schema::{AncCountQuery, SlotAncCount};
use crate::direct_match::concepts::vm_ir::schema::{AxisExec, ClauseId, EdgeId, SourceBytes};
use crate::direct_match::concepts::vm_ops::schema::{DirectItemsGranularity, VmProgram};
use crate::direct_match::schema::BoundSlot;
use crate::direct_walk::schema::AncestorFrame;
use rustc_hash::FxHashMap;
use ryo_language::walk::concepts::syntax_tree::schema::{NodeFacts, SyntaxToken};
use ryo_language::{Count, FieldCode, Flag, KindBits, Offset};
use ryo_plan::pattern_plan::types::MatchProperty;
use std::collections::BTreeMap;

/// Whether the matcher session should cache direct tokens on the currently visited root node.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RootTokenCache {
    /// Cache `TokenSelection::All` on the visited root node across multiple clauses.
    Cache,
    /// Query tokens directly without caching on the visited root node.
    Direct,
}

/// Anchor metadata identifying one lexical token or source line root candidate.
#[derive(Clone, Copy, Debug)]
pub struct TokenRootAnchor<Node> {
    /// Enclosing AST node frame owning the token or line.
    pub owner: AncestorFrame<Node>,
    /// Matched lexical token or synthetic line token.
    pub token: SyntaxToken,
    /// Zero-based positional index within the owner's token list or line array.
    pub field_index: Count,
}

/// Reusable lifetime-free per-worker matcher scratch owned outside stateless [`MatcherServicePort`].
#[derive(Debug)]
pub struct MatcherScratch(pub(super) MatcherWorkerScratch);

/// Incremental per-kind ancestor count stored in `NodeStep::base_anc_counts`.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct AncKindCount(pub u32);

/// Per-node borrowed traversal context slices (pure data, zero dependencies).
#[derive(Debug)]
pub struct NodeStep<'a, Node> {
    /// Original UTF-8 source bytes.
    pub source: SourceBytes<'a>,
    /// Lazily populated line-start offsets.
    pub line_starts: &'a mut Vec<Count>,
    /// Ancestors borrowed from `direct_walk`.
    pub base_ancestors: &'a [AncestorFrame<Node>],
    /// O(1) incremental per-`KindBits` counts mirroring `base_ancestors` (empty iff `base_ancestors` is empty).
    pub base_anc_counts: &'a [AncKindCount],
    /// Extra ancestors pushed while descending.
    pub extra_ancestors: &'a mut Vec<AncestorFrame<Node>>,
    /// Source line tokens populated during `line` root evaluation (`prev`/`next` line axes).
    pub line_tokens: &'a [SyntaxToken],
}

/// Co-mutated traversal step and structural-hit sink passed into one matcher invocation.
#[derive(Debug)]
pub struct VmMatchTarget<'a, 's, Node> {
    /// Per-node borrowed traversal context slices.
    pub step: &'a mut NodeStep<'s, Node>,
    /// Output flat hit batch collecting surviving structural hits.
    pub hits: &'a mut MatchedHits<Node>,
}

/// Candidate value held in a VM register.
#[derive(Clone, Copy)]
pub(super) enum Cand<Node> {
    /// AST node candidate with cached facts and optional field index.
    Node {
        /// AST node handle.
        node: Node,
        /// Cached node facts (kind, field, span, operator tag).
        facts: NodeFacts,
        /// Zero-based field ordinal or `UNRESOLVED_FI`.
        fi: Count,
    },
    /// Direct lexical token or source line candidate.
    Token {
        /// Enclosing owner AST node frame.
        owner: AncestorFrame<Node>,
        /// Lexical token metadata and byte span.
        token: SyntaxToken,
        /// Field ordinal, or `UNRESOLVED_FI` in the significant token view.
        fi: Count,
        /// Token rank in the direct list or, until resolved, the significant list.
        pos: Count,
    },
}

/// Outcome of projecting a cached direct item into a VM candidate.
#[derive(Clone, Copy)]
pub(super) enum CandFound<Node> {
    /// Item did not match the requested `MatchElement`.
    Absent,
    /// Projected VM candidate.
    Found(Cand<Node>),
}

/// Fixed-size VM register slot eliminating per-file heap allocation for the register file.
#[derive(Clone, Copy)]
pub(super) enum RegSlot<Node> {
    /// Register has not yet been written in the current derivation.
    Unset,
    /// Register holds a live AST node or token candidate.
    Bound(Cand<Node>),
}

/// Stack-backed capture-slot stack exposing one contiguous `&[BoundSlot<Node>]` with zero `unsafe`.
pub(super) struct BoundSlotsBuf<Node> {
    /// Fixed inline array covering up to `INLINE_SLOTS_CAP` simultaneously bound slots.
    pub(super) inline: [BoundSlot<Node>; INLINE_SLOTS_CAP],
    /// Number of valid entries in `inline` when `backing == SlotsBacking::Inline`.
    pub(super) inline_len: Count,
    /// Heap overflow storage used only when a derivation exceeds `INLINE_SLOTS_CAP` slots.
    pub(super) overflow: Vec<BoundSlot<Node>>,
    /// Which buffer currently holds the live slot entries.
    pub(super) backing: SlotsBacking,
}

/// One running extreme for an ordered sibling prefix projection.
#[derive(Clone, Copy)]
pub(super) struct PrefixScan {
    /// Actual sibling kind.
    pub(super) kind: KindBits,
    /// Prefix already visited, including absent names.
    pub(super) seen: Count,
    /// Upper bound on records from this direct kind.
    pub(super) width: Count,
    /// Half-open record range start.
    pub(super) start: Count,
    /// Next free record position.
    pub(super) stop: Count,
}

/// Borrowed view of one direction on the current parent prefix projection.
pub(super) struct PrefixIndex<'a> {
    /// One ordered lane per distinct kind.
    pub(super) by_kind: &'a mut [PrefixScan],
    /// File-local storage for name changes.
    pub(super) history: &'a mut PrefixHistory,
}

/// One arena for the active preorder path. Marks are offsets, so growing any column never invalidates a live parent.
pub(super) struct PrefixStack<Node> {
    /// Bound parent and arena marks at each live depth.
    pub(super) path: Vec<PrefixFrame<Node>>,
    /// Per-kind frontiers for both comparison directions.
    pub(super) scans: Vec<PrefixScan>,
    /// Front-coded records shared by the live scans.
    pub(super) history: PrefixHistory,
}

/// Cached direct child node or lexical token of a parent node.
#[derive(Clone, Copy)]
pub(super) enum CachedDirectItem<Node> {
    /// Direct child AST node with cached facts and per-field child ordinal.
    Node {
        /// Child AST node handle.
        node: Node,
        /// Cached child node facts.
        facts: NodeFacts,
        /// Zero-based per-field child node ordinal.
        idx: Count,
    },
    /// Direct lexical token with token index.
    Token {
        /// Lexical token metadata and byte span.
        token: SyntaxToken,
        /// Zero-based token ordinal.
        idx: Count,
        /// End of the latest non-trivia item, as a direct-list index.
        significant_end: Count,
    },
}

/// File-local dense correspondence between direct token views.
pub(super) struct TokenRanks<Node> {
    /// One range per referenced owner, independent of the path reaching it.
    pub(super) owners: FxHashMap<Node, SignificantOrdinalRange>,
    /// Contiguous addresses by significant ordinal, shared across all owners.
    pub(super) locations: Vec<TokenLocation>,
}

/// One exact ordinal space of an owning direct list.
pub(super) struct DirectList<Node> {
    /// The ordinal space of these items.
    pub(super) granularity: DirectItemsGranularity,
    /// Raised once this list is populated, including an empty list.
    pub(super) loaded: Flag,
    /// Raised when index order follows source start offsets.
    pub(super) sorted_by_start: Flag,
    /// Cached direct child nodes and tokens.
    pub(super) items: Vec<CachedDirectItem<Node>>,
}

/// One slot in the direct-items cache.
pub(super) struct DirectItemsSlot<Node> {
    /// Parent AST node whose direct children/tokens populate `items`.
    pub(super) owner: RootNode<Node>,
    /// Replacement credit shared by the exact views.
    pub(super) credit: Count,
    /// Cost of materializing this parent, across the ordinal spaces.
    pub(super) cost: Count,
    /// Contents in the requested ordinal space.
    pub(super) active: DirectList<Node>,
    /// Inactive ordinal spaces, populated only on demand.
    pub(super) alternates: [DirectList<Node>; 2],
}

/// Stack order for bounded `GreedyDual` replacement with recency protection.
pub(super) struct SlotOrder {
    /// Most recently used slot first. Moving indices keeps cursors stable.
    pub(super) recent: [Count; SIBLING_INDEX_SLOTS],
    /// Lowest credit paid on eviction.
    pub(super) floor: Count,
}

/// Direct-items bounded cache owned by `MatcherState`.
pub(super) struct DirectItemsCache<Node> {
    /// One projection per referenced syntax owner in this file.
    pub(super) ranks: TokenRanks<Node>,
    /// Fixed-size array of bounded cache slots.
    pub(super) slots: [DirectItemsSlot<Node>; DIRECT_ITEMS_SLOTS],
    /// Recency and replacement apply to owners, independent of token requests.
    pub(super) order: SlotOrder,
    /// One recyclable set of direct views per nested index build.
    pub(super) spares: Vec<DirectItemsSlot<Node>>,
}

/// One slot in the sibling key bounded index.
pub(super) struct SiblingKeyIndex<Node> {
    /// Tag identifying which parent, edge, and mode built this index.
    pub(super) tag: SiblingIndexTag<Node>,
    /// Hash buckets mapping `KeyHash` to inline or CSR direct-item indices.
    pub(super) buckets: FxHashMap<KeyHash, SiblingBucket>,
    /// Flat CSR backing array storing sealed multi-entry (3+) bucket slices.
    pub(super) bucket_entries: Vec<Count>,
    /// Raised when at least two items share a hash bucket.
    pub(super) has_any_duplicate: Flag,
    /// `GreedyDual` credit, measured in direct items to revisit on eviction.
    pub(super) credit: Count,
    /// Monotonic build generation incremented whenever this slot is populated.
    pub(super) build_gen: BuildGen,
    /// Active `build_sibling_index` nesting depth pinning this slot against eviction.
    pub(super) build_depth: BuildDepth,
}

/// Sibling key bounded index owned by `MatcherState`.
pub(super) struct SiblingKeyCache<Node> {
    /// Fixed-size array of sibling hash index slots.
    pub(super) slots: [SiblingKeyIndex<Node>; SIBLING_INDEX_SLOTS],
    /// Re-entrant build-time posting links for 3+ entry sibling buckets.
    pub(super) build_links: Vec<SibBuildLink>,
    /// Re-entrant build-time multi-entry sibling bucket headers.
    pub(super) build_heads: Vec<SibBuildHead>,
    /// Replacement order shared by all projections.
    pub(super) order: SlotOrder,
    /// Monotonic build generation counter assigned when any slot is populated.
    pub(super) next_gen: BuildGen,
}

/// Structural O(1) shard registry belonging to one `(EdgeId, StopScopeKey)`.
pub(super) struct EdgeShardList<Node> {
    /// Inline storage for the first shard entry before spilling to heap-backed collections.
    pub(super) first: FirstShardEntry<Node>,
    /// Flat slab of registered shard entries once spilled (`>= 2` entries).
    pub(super) entries: Vec<ShardEntry<Node>>,
    /// O(1) lookup from shard root `OwnerKey` to head index in `entries` (populated once spilled).
    pub(super) root_to_entry: FxHashMap<OwnerKey, OwnerIdx>,
    /// Active shard counts keyed by `root_depth` for O(1) shallower-depth checks (populated once spilled).
    pub(super) depth_counts: BTreeMap<TreeDepth, ShardCount>,
    /// Most recently hit or registered active entry index (`NO_OWNER_IDX` if none).
    pub(super) last_hit_entry: OwnerIdx,
    /// Most recently built active entry index (`NO_OWNER_IDX` if none), used for O(1) expansion detection.
    pub(super) last_built_entry: OwnerIdx,
    /// Total currently active shards in this list.
    pub(super) active_count: ShardCount,
}

/// One sparse, flat subtree-sharded `DescKeyIndex` slot (zero full-file Euler tour, zero per-bucket `Vec`).
pub(super) struct DescKeyIndex<Node> {
    /// Exclusive preorder exit ordinal of this shard's root subtree.
    pub(super) root_exit: PreorderPos,
    /// Grammar-preorder list of matching candidate nodes in this shard.
    pub(super) cands: Vec<CachedDescNode<Node>>,
    /// Lazily materialized 8-byte parent-linked ancestor frames referencing `owners`.
    pub(super) anc_pool: Vec<CachedAncNode>,
    /// Preorder list of interior ancestor owners in this shard that contain >= 1 matching candidate.
    pub(super) owners: Vec<OwnerInterval<Node>>,
    /// O(1) structural owner lookup mapping `OwnerKey` to head index in `owners`.
    pub(super) owner_lookup: FxHashMap<OwnerKey, OwnerIdx>,
    /// Flat absolute `AncCountQuery` counts for real candidates only (`cands.len() * query_len`).
    pub(super) cand_abs_anc_counts: Vec<AncCount>,
    /// Flat absolute `AncCountQuery` counts for recorded ancestor owners (`owners.len() * query_len`).
    pub(super) owner_abs_anc_counts: Vec<AncCount>,
    /// Hash buckets keyed by `(KeyHash, stop_region)` storing compact 16-byte `DescBucketRef`s.
    pub(super) buckets: FxHashMap<DescBucketKey, DescBucketRef>,
    /// Single flat CSR backing array for all multi-entry buckets in exact grammar preorder.
    pub(super) bucket_preorder: Vec<Count>,
    /// Flat bottom-up Merge-Sort Tree `start` levels (`1..levels`) ONLY for non-monotonic buckets.
    pub(super) bucket_mst_starts: Vec<Offset>,
    /// Monotonic build generation incremented whenever this slot is populated.
    pub(super) build_gen: BuildGen,
    /// Active `build_desc_index` nesting depth pinning this slot.
    pub(super) build_depth: BuildDepth,
}

/// Subtree-sharded per-`EdgeId` descendant key hash index cache owned by `MatcherState`.
pub(super) struct DescKeyCache<Node> {
    /// Built subtree-sharded descendant hash index slots.
    pub(super) slots: Vec<DescKeyIndex<Node>>,
    /// Reclaimed unpinned slot indices ready for zero-growth reuse on subsequent builds.
    pub(super) free_slots: Vec<Count>,
    /// Recycled lifetime-free slot buffers carried across files from `MatcherWorkerScratch`.
    pub(super) recycled_slots: Vec<RecycledDescSlot>,
    /// Per-`(EdgeId, StopScopeKey)` structural shard registries indexed via `slot_lookup`.
    pub(super) edge_lists: Vec<EdgeShardList<Node>>,
    /// Recycled lifetime-free `EdgeShardList` maps carried across files from `MatcherWorkerScratch`.
    pub(super) recycled_edge_lists: Vec<RecycledEdgeList>,
    /// O(1) lookup from `(EdgeId, StopScopeKey)` to its `EdgeShardList` index in `edge_lists`.
    pub(super) slot_lookup: FxHashMap<EdgeScopeKey, Count>,
    /// Interned stop-boundary nodes distinguishing same-span distinct stop AST nodes.
    pub(super) stop_nodes: Vec<StopNodeEntry<Node>>,
    /// O(1) lookup from `OwnerKey` to head index in `stop_nodes`.
    pub(super) stop_node_lookup: FxHashMap<OwnerKey, OwnerIdx>,
    /// Per-`EdgeId` incremental ancestor-path stop caches indexed via `stop_cache_lookup`.
    pub(super) stop_caches: Vec<StopPathCache<Node>>,
    /// Recycled lifetime-free `StopPathCache::stops` buffers carried across files.
    pub(super) recycled_stop_vecs: Vec<Vec<StopDepthEntry>>,
    /// O(1) lookup from `EdgeId` to its `StopPathCache` index in `stop_caches`.
    pub(super) stop_cache_lookup: FxHashMap<EdgeId, Count>,
    /// Re-entrant build-time iterative DFS stack across nested `build_desc_index`.
    pub(super) build_dfs_stack: Vec<DescDfsStep<Node>>,
    /// Re-entrant build-time scratch stack of open ancestor frames across nested `build_desc_index`.
    pub(super) build_open_stack: Vec<BuildOpenFrame<Node>>,
    /// Re-entrant build-time running `abs_counts` stack across nested `build_desc_index`.
    pub(super) build_abs_counts: Vec<AncCount>,
    /// Re-entrant build-time per-open-frame proper-ancestor count snapshots across nested builds.
    pub(super) build_frame_abs: Vec<AncCount>,
    /// Re-entrant build-time posting links for multi-entry buckets prior to CSR sealing.
    pub(super) build_links: Vec<BuildBucketLink>,
    /// Re-entrant build-time multi-entry bucket headers prior to CSR sealing.
    pub(super) build_multi_heads: Vec<BuildMultiHead>,
    /// Re-entrant stack of pending `KeyedNested` candidates awaiting lazy materialization on key hit.
    pub(super) pending_nested: Vec<PendingNestedCand<Node>>,
    /// Monotonic build generation counter assigned when any slot is populated.
    pub(super) next_gen: BuildGen,
    /// Number of slots currently pinned (`build_depth > 0`).
    pub(super) active_pinned: BuildDepth,
    /// Peak simultaneously pinned slots observed during this per-file session.
    pub(super) peak_pinned: BuildDepth,
    /// Total candidate entries inspected during keyed descendant bucket probes in this session.
    pub(super) probe_visits: WorkSteps,
    /// Total cursor work steps (binary searches, Merge-Sort Tree nodes, and candidate pops) in this session.
    pub(super) probe_work_steps: WorkSteps,
    /// Total `anc_pool` parent links traversed during keyed descendant ancestor restoration.
    pub(super) anc_walk_steps: WorkSteps,
    /// Total candidate entries materialized across all shard builds in this session.
    pub(super) total_built_cands: WorkSteps,
    /// Total owner-table probe steps executed across shard lookups.
    pub(super) owner_lookup_steps: WorkSteps,
    /// Total shard-registry insertion/lookup steps executed.
    pub(super) shard_register_steps: WorkSteps,
    /// Total ancestor frames inspected by incremental stop-scope resolution.
    pub(super) stop_resolve_steps: WorkSteps,
}

/// Worker-local lifetime-free reusable buffers persisted across files by `MatcherService`.
#[derive(Debug)]
pub(super) struct MatcherWorkerScratch {
    /// Cached direct tokens of `root_node`.
    pub(super) root_tokens: Vec<SyntaxToken>,
    /// Reusable scratch buffer for lexical token lists.
    pub(super) toks_buf: Vec<SyntaxToken>,
    /// Reusable per-field child ordinal counter used while populating direct-items slots.
    pub(super) field_counts: FxHashMap<FieldCode, Count>,
    /// End indices into `snap_slots` and pinned `anc_pool` watermarks delimiting captured snapshots.
    pub(super) snap_ends: Vec<SnapEnd>,
    /// Stack of active exact sibling key filters verified at `EndSub`.
    pub(super) key_stack: Vec<ActiveKeyFilter>,
    /// Flat per-root pool of precomputed `SlotAncCount` values referenced by `AncKindsRef`.
    pub(super) anc_pool: Vec<SlotAncCount>,
    /// Live O(1) incremental ancestor counts for each `AncCountQuery` of the active clause.
    pub(super) anc_query_counts: Vec<AncCount>,
    /// Stack of saved `anc_query_counts` snapshots across axis continuations and DFS walks.
    pub(super) anc_query_save: Vec<AncCount>,
    /// Reusable encoded tuple key scratch buffer for `CheckTupleSet`.
    pub(super) tuple_buf: TupleKeyBuf,
    /// Reusable ancestor-probe memo table persisted across files.
    pub(super) anc_probe_memo: FxHashMap<EdgeNodeKey, MemoProbeEntry>,
    /// Reusable ancestor-chain memo table persisted across files.
    pub(super) anc_chain_memo: FxHashMap<EdgeNodeKey, MemoProbeEntry>,
    /// Reusable semantic negative-memo table persisted across files.
    pub(super) sem_neg_memo: FxHashMap<EdgeNodeKey, MemoNodeIdx>,
    /// Reusable hash-bucket tables backing `SiblingKeyCache::slots`.
    pub(super) sibling_buckets: [FxHashMap<KeyHash, SiblingBucket>; SIBLING_INDEX_SLOTS],
    /// Reusable flat CSR entry arrays backing `SiblingKeyCache::slots`.
    pub(super) sibling_bucket_entries: [Vec<Count>; SIBLING_INDEX_SLOTS],
    /// Re-entrant build-time posting links for multi-entry sibling buckets.
    pub(super) sibling_build_links: Vec<SibBuildLink>,
    /// Re-entrant build-time headers for multi-entry sibling buckets.
    pub(super) sibling_build_heads: Vec<SibBuildHead>,
    /// Reclaimed unpinned descendant shard slot indices.
    pub(super) desc_free_slots: Vec<Count>,
    /// Pooled lifetime-free buffers harvested from `DescKeyIndex` slots across files.
    pub(super) desc_recycled_slots: Vec<RecycledDescSlot>,
    /// Pooled lifetime-free maps harvested from `EdgeShardList` entries across files.
    pub(super) desc_recycled_edge_lists: Vec<RecycledEdgeList>,
    /// Pooled lifetime-free `StopPathCache::stops` buffers across files.
    pub(super) desc_recycled_stop_vecs: Vec<Vec<StopDepthEntry>>,
    /// O(1) lookup from `(EdgeId, StopScopeKey)` to `EdgeShardList` index.
    pub(super) desc_slot_lookup: FxHashMap<EdgeScopeKey, Count>,
    /// O(1) lookup from `OwnerKey` to head index in `stop_nodes`.
    pub(super) desc_stop_node_lookup: FxHashMap<OwnerKey, OwnerIdx>,
    /// O(1) lookup from `EdgeId` to `StopPathCache` index.
    pub(super) desc_stop_cache_lookup: FxHashMap<EdgeId, Count>,
    /// Re-entrant build-time running `abs_counts` stack across nested `build_desc_index`.
    pub(super) desc_build_abs_counts: Vec<AncCount>,
    /// Re-entrant build-time per-open-frame proper-ancestor count snapshots.
    pub(super) desc_build_frame_abs: Vec<AncCount>,
    /// Re-entrant build-time posting links for multi-entry descendant buckets.
    pub(super) desc_build_links: Vec<BuildBucketLink>,
    /// Re-entrant build-time multi-entry descendant bucket headers.
    pub(super) desc_build_multi_heads: Vec<BuildMultiHead>,
}

/// Reusable per-file VM state owned by `MatcherSessionService` (zero per-node allocations).
pub(super) struct MatcherState<Node> {
    /// Ordered self-joins over the active root path.
    pub(super) prefixes: PrefixStack<Node>,
    /// Currently visited root AST node for root-token caching.
    pub(super) root_node: RootNode<Node>,
    /// Cached direct tokens of `root_node`.
    pub(super) root_tokens: Vec<SyntaxToken>,
    /// Selection granularity currently cached in `root_tokens`.
    pub(super) root_tokens_state: RootTokenState,
    /// Whether root-token caching is enabled for the current node.
    pub(super) cache_root_tokens: RootTokenCache,
    /// Bounded cache of keyed sibling hash indices.
    pub(super) sibling_index: SiblingKeyCache<Node>,
    /// Bounded cache of keyed descendant hash indices.
    pub(super) desc_index: DescKeyCache<Node>,
    /// Reusable scratch buffer for child/field AST node lists.
    pub(super) nodes_buf: Vec<Node>,
    /// Reusable scratch buffer for lexical token lists.
    pub(super) toks_buf: Vec<SyntaxToken>,
    /// Reusable scratch buffer for sibling direct-item slices.
    pub(super) sib_scratch: Vec<CachedDirectItem<Node>>,
    /// Reusable per-field child ordinal counter used while populating direct-items slots.
    pub(super) field_counts: FxHashMap<FieldCode, Count>,
    /// Bounded cache of direct child/token lists.
    pub(super) direct_items: DirectItemsCache<Node>,
    /// Flat inline register file holding active VM candidates (zero heap allocation).
    pub(super) regs: [RegSlot<Node>; MAX_VM_REGS],
    /// Stack of bound capture slots for the active derivation path (inline for <= 4 slots).
    pub(super) slots: BoundSlotsBuf<Node>,
    /// Continuation frame stack parallel to `cont_end_pc`.
    pub(super) conts: [EndFrame; MAX_VM_REGS],
    /// Expected `EndSub` program counter for each continuation depth.
    pub(super) cont_end_pc: [PcPos; MAX_VM_REGS],
    /// Current active depth of `conts` and `cont_end_pc`.
    pub(super) cont_depth: Count,
    /// Flattened slot snapshots captured by `EndFrame::Collect`.
    pub(super) snap_slots: Vec<BoundSlot<Node>>,
    /// End indices into `snap_slots` and pinned `anc_pool` watermarks delimiting each captured snapshot.
    pub(super) snap_ends: Vec<SnapEnd>,
    /// Stack of active exact sibling key filters verified at `EndSub`.
    pub(super) key_stack: Vec<ActiveKeyFilter>,
    /// Active `CollectKeys` outer-slot skip watermark during cacheable key-index construction.
    pub(super) collect_keys_base: CollectKeysBase,
    /// Scratch stack for saving/restoring `extra_ancestors` across continuations.
    pub(super) anc_save: Vec<AncestorFrame<Node>>,
    /// Flat per-root pool of precomputed `SlotAncCount` values referenced by `AncKindsRef`.
    pub(super) anc_pool: Vec<SlotAncCount>,
    /// Peak `anc_pool.len()` observed during this session.
    pub(super) anc_pool_peak: Count,
    /// Live O(1) incremental ancestor counts for each `AncCountQuery` of the active clause.
    pub(super) anc_query_counts: Vec<AncCount>,
    /// Stack of saved `anc_query_counts` snapshots across axis continuations and DFS walks.
    pub(super) anc_query_save: Vec<AncCount>,
    /// Total per-kind counter reads performed during `run_vm` ancestor initialization.
    pub(super) anc_init_steps: WorkSteps,
    /// Memoization table for ancestor probe outcomes keyed by `(edge_id, node_identity)`.
    pub(super) anc_probe_memo: FxHashMap<EdgeNodeKey, MemoProbeEntry>,
    /// Memoization table for enclosing ancestor/nearest chain outcomes keyed by `(edge_id, node_identity)`.
    pub(super) anc_chain_memo: FxHashMap<EdgeNodeKey, MemoProbeEntry>,
    /// Flat per-file node table verifying exact `Node` equality for recycled lifetime-free memo maps.
    pub(super) memo_nodes: Vec<Node>,
    /// Reusable bounded scratch stack recording visited frames during one ancestor-chain walk.
    pub(super) anc_chain_scratch: Vec<AncChainEntry<Node>>,
    /// Reusable bounded iterative DFS worklist stack for `descendant` traversal.
    pub(super) desc_stack: Vec<DescWorkItem<Node>>,
    /// Reusable bounded iterative worklist stack for `through` wrapper unwrapping.
    pub(super) through_work: Vec<ThroughWorkItem<Node>>,
    /// Negative memoization table for semantic edge probes referencing `memo_nodes`.
    pub(super) sem_neg_memo: FxHashMap<EdgeNodeKey, MemoNodeIdx>,
    /// Reusable encoded tuple key scratch buffer for `CheckTupleSet`.
    pub(super) tuple_buf: TupleKeyBuf,
}

/// Per-call pure-data execution context passed through VM dispatch (zero dependencies).
pub(super) struct VmRun<'a, 'b, Node> {
    /// Mutable per-node traversal context (source, ancestors, timing).
    pub(super) step: &'a mut NodeStep<'b, Node>,
    /// Original `base_ancestors` slice retained for restoration after truncation.
    pub(super) orig_base: &'b [AncestorFrame<Node>],
    /// Compiled flat register VM program being executed.
    pub(super) prog: &'a VmProgram,
    /// Clause identifier attached to emitted hits.
    pub(super) cid: ClauseId,
    /// Sorted capture slots with an observable field ordinal.
    pub(super) indexed_slots: &'a [Count],
    /// Deduplicated `ancestor_count(slot, kinds)` specifications for this clause.
    pub(super) anc_count_queries: &'a [AncCountQuery],
    /// Output flat hit batch accumulating surviving structural hits.
    pub(super) hits: &'a mut MatchedHits<Node>,
}

/// Unified `Seal` quantifier frame tracking candidate counts and slot snapshots.
pub(super) struct AxisSession {
    /// Destination register ordinal receiving each candidate.
    pub(super) dst: Count,
    /// Program counter of the first instruction inside the sealed sub-block.
    pub(super) sub_pc: Count,
    /// Program counter immediately following the sealed sub-block.
    pub(super) cont_pc: Count,
    /// Program counter of the matching `EndSub` instruction.
    pub(super) end_pc: PcPos,
    /// Quantifier execution strategy (`Probe*`, `Stream*`, `Collect*`).
    pub(super) exec: AxisExec,
    /// Length of `MatcherState::slots` before starting this axis.
    pub(super) saved_slots: Count,
    /// Length of `MatcherState::anc_pool` before starting this axis.
    pub(super) saved_anc_pool: Count,
    /// Snapshot offset in `MatcherState::anc_query_save` holding the owner's `anc_query_counts`.
    pub(super) saved_anc_counts: Count,
    /// Number of matching candidates observed so far.
    pub(super) cand_count: Count,
    /// Base offset into `MatcherState::snap_slots` for this session.
    pub(super) snap_base_slots: Count,
    /// Base offset into `MatcherState::snap_ends` for this session.
    pub(super) snap_base_ends: Count,
    /// Ancestor restoration recipe for `Stream` continuations.
    pub(super) anc_delta: AncDelta,
    /// Raised when this axis pushed an `ActiveKeyFilter` onto `key_stack`.
    pub(super) key_pushed: Flag,
}

/// Combined mutable execution run and active axis session (eliminates multi-`&mut` threading).
pub(super) struct AxisEval<'a, 'b, 'c, Node> {
    /// Active VM execution run context.
    pub(super) run: &'a mut VmRun<'b, 'c, Node>,
    /// Active quantifier session state for the current axis.
    pub(super) sess: AxisSession,
}

/// Half-open cursor `[lo, hi)` over a single sorted `SiblingBucket`.
#[derive(Clone, Copy)]
pub(super) struct BucketRange {
    /// Inclusive lower bound inside the bucket slice.
    pub(super) lo: Count,
    /// Exclusive upper bound inside the bucket slice.
    pub(super) hi: Count,
}

/// Lazy single- or dual-hash cursor merging sorted sibling bucket indices in exact order.
#[derive(Clone, Copy)]
pub(super) struct SibBucketCursor {
    /// First bucket hash key.
    pub(super) h1: KeyHash,
    /// Half-open range over bucket `h1`.
    pub(super) r1: BucketRange,
    /// Optional second bucket hash key (`h2 == h1` when single-hash).
    pub(super) h2: KeyHash,
    /// Half-open range over bucket `h2` (`lo == hi` when single-hash).
    pub(super) r2: BucketRange,
}

/// Half-open index cursor `[lo, hi)` over one descendant bucket's grammar-preorder slice.
#[derive(Clone, Copy)]
pub(super) struct DescBucketRange {
    /// Inclusive lower bound in the bucket slice.
    pub(super) lo: Count,
    /// Exclusive upper bound in the bucket slice.
    pub(super) hi: Count,
}

/// Lazy single-bucket cursor combining O(log B) preorder bounds with optional MST start pruning.
#[derive(Clone, Copy)]
pub(super) struct DescBucketCursor {
    /// Bucket hash key inside `DescKeyIndex::buckets`.
    pub(super) hash: KeyHash,
    /// Remaining half-open slice range inside the bucket's preorder array.
    pub(super) range: DescBucketRange,
    /// Merge-Sort Tree offset in `bucket_mst_starts`, or `NO_MST_OFFSET` if monotonic / unbounded.
    pub(super) mst_off: MstOffset,
    /// Cached next qualifying candidate in this bucket.
    pub(super) peek: DescBucketPeek,
}

/// Cached peek slot for one bucket inside `DescProbeCursor`.
#[derive(Clone, Copy)]
pub(super) enum DescBucketPeek {
    /// Next qualifying position has not yet been fetched.
    Pending,
    /// Bucket has a ready qualifying candidate at local index `pos`.
    Ready {
        /// Local index inside the bucket's preorder slice.
        pos: Count,
        /// Candidate index inside `DescKeyIndex::cands`.
        cand_idx: Count,
    },
    /// No further qualifying candidates exist in this bucket.
    Exhausted,
}

/// Lazy single- or dual-bucket merge cursor yielding qualifying descendants in exact grammar preorder.
#[derive(Clone, Copy)]
pub(super) struct DescProbeCursor {
    /// Primary bucket cursor (`h1`).
    pub(super) first: DescBucketCursor,
    /// Raised when a distinct secondary bucket (`h2`) is also merged.
    pub(super) use_second: Flag,
    /// Optional secondary bucket cursor (`h2` for inferred floats; unused when `use_second == Lowered`).
    pub(super) second: DescBucketCursor,
    /// Minimum allowed `span.start` byte offset for probe filtering.
    pub(super) min_end_req: Offset,
    /// Maximum allowed `span.start` byte offset for probe filtering.
    pub(super) max_start_allowed: Offset,
    /// Target `DescKeyIndex` slot index.
    pub(super) dslot: Count,
    /// Target stop-region identifier.
    pub(super) stop_region: StopRegionId,
}

/// Decoded keyed-sibling parameters unpacked from `SibKeyMode` and owner context.
pub(super) struct KeyedPlan<Node> {
    pub(super) parent: AncestorFrame<Node>,
    pub(super) sidx: Count,
    pub(super) width: Count,
    pub(super) opos: Count,
    pub(super) saved_granularity: DirectItemsGranularity,
    pub(super) saved_sorted: Flag,
    pub(super) sibling: Count,
    pub(super) owner_bound: BoundSlot<Node>,
    pub(super) property: MatchProperty,
    pub(super) key_is_root: Flag,
    pub(super) cacheable: Flag,
    pub(super) is_child_nav: Flag,
    pub(super) reverse_last: Flag,
    pub(super) owner_is_indexed_self: Flag,
}

/// Active hash-index probe metadata bundled for lazy sibling bucket iteration.
#[derive(Clone, Copy)]
pub(super) struct KeyedProbeState {
    pub(super) kslot: Count,
    pub(super) expected_gen: BuildGen,
    pub(super) wanted_hash: HashedKey,
}

/// Outcome of decoding `SibKeyMode` and validating non-emptiness bounds.
pub(super) enum PlanInit<Node> {
    Empty,
    Ready(KeyedPlan<Node>),
}

/// Target cache slots and tag for `build_sibling_index`.
#[derive(Clone, Copy)]
pub(super) struct IndexBuildTarget<Node> {
    pub(super) sidx: Count,
    pub(super) kslot: Count,
    pub(super) tag: SiblingIndexTag<Node>,
}

/// Detached direct-items slot paired with the new build generation for a sibling index build.
pub(super) struct SiblingBuildBegin<Node> {
    pub(super) group: DirectItemsSlot<Node>,
    pub(super) build_gen: BuildGen,
}

/// Rebuilt sibling key slot coordinates returned after lazy eviction recovery.
#[derive(Clone, Copy)]
pub(super) struct RebuiltSiblingSlot {
    pub(super) kslot: Count,
    pub(super) build_gen: BuildGen,
    pub(super) sidx: Count,
}

/// Entrypoint owner node and resolved byte-offset bounds for `exec_desc_keyed`.
#[derive(Clone, Copy)]
pub(super) struct DescKeyedEntry<Node> {
    pub(super) owner_node: Node,
    pub(super) owner_facts: NodeFacts,
    pub(super) min_end_req: Offset,
    pub(super) max_start_allowed: Offset,
}

/// Decoded keyed-descendant execution parameters unpacked from `SibKeyMode`.
pub(super) struct DescKeyedPlan<Node> {
    pub(super) sibling: Count,
    pub(super) owner_bound: BoundSlot<Node>,
    pub(super) property: MatchProperty,
    pub(super) key_is_root: Flag,
    pub(super) reverse_last: Flag,
    pub(super) min_end_req: Offset,
    pub(super) max_start_allowed: Offset,
}

/// Active descendant hash-index probe metadata bundled for lazy bucket iteration.
#[derive(Clone, Copy)]
pub(super) struct DescProbeState {
    pub(super) dslot: Count,
    pub(super) expected_gen: BuildGen,
    pub(super) wanted_hash: HashedKey,
    pub(super) owner_enter: PreorderPos,
    pub(super) owner_exit: PreorderPos,
    pub(super) owner_region: StopRegionId,
    pub(super) owner_abs_off: Count,
}

/// Immutable per-build sweep configuration passed to `sweep_subtree_for_desc_index`.
#[derive(Clone, Copy)]
pub(super) struct BuildSweepSpec {
    pub(super) mat: CandMatSpec,
    pub(super) edge_idx: Count,
    pub(super) build_gen: BuildGen,
    pub(super) root_depth: TreeDepth,
    pub(super) scope: StopScopeKey,
    pub(super) track_anc_frames: Flag,
    pub(super) has_stops: Flag,
    pub(super) dfs_base: Count,
    pub(super) links_base: Count,
    pub(super) heads_base: Count,
}

/// Outcome of decoding `spec.key_mode` for keyed descendant execution.
pub(super) enum DescPlanInit<Node> {
    Empty,
    Ready(DescKeyedPlan<Node>),
}

/// Saved re-entrant build-time scratch stack watermarks for `release_build_scratch`.
#[derive(Clone, Copy)]
pub(super) struct BuildScratchMarks {
    pub(super) dfs: Count,
    pub(super) open: Count,
    pub(super) abs_counts: Count,
    pub(super) frame_abs: Count,
    pub(super) links: Count,
    pub(super) heads: Count,
}

/// Resolved byte-offset window pruning descendant traversal.
#[derive(Clone, Copy)]
pub(super) enum DescSpanWindow {
    Empty,
    Window {
        min_end_req: Offset,
        max_start_allowed: Offset,
    },
}
