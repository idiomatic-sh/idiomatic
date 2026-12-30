//! Pure passive domain value types, transparent newtypes, composite map keys, and POD cache records.

use crate::direct_match::concepts::vm_ir::schema::{
    AncScope, CompiledFactTest, DescAncDepth, EdgeId, KindFilter, KindSpec, SourceBytes,
};
use crate::direct_match::concepts::vm_ops::schema::DirectItemsGranularity;
use crate::direct_match::schema::{BoundSlot, NodeIdentity};
use crate::direct_walk::schema::AncestorFrame;
use compact_str::CompactString;
use rustc_hash::FxHashMap;
use ryo_language::walk::concepts::syntax_stream::schema::{ExpressionKey, FloatPrecision};
use ryo_language::walk::concepts::syntax_tree::schema::{KindMask, NodeFacts, TokenSelection};
use ryo_language::{ByteSpan, Count, Flag, KindBits, Offset};
use ryo_plan::pattern_plan::types::{MatchElement, MatchProperty};
use std::cmp::Ordering;
use std::collections::BTreeMap;

/// Sentinel parent index indicating the root of a parent-linked ancestor chain in `DescKeyIndex::anc_pool`.
pub(super) const NO_ANC_PARENT: AncPoolIdx = AncPoolIdx(u32::MAX);

/// Sentinel stop-region identifier indicating no proper ancestor matches `spec.stops`.
pub(super) const NO_STOP_REGION: StopRegionId = StopRegionId(u32::MAX);

/// Sentinel `mst_off` offset indicating bucket `preorder` is already start-monotonic.
pub(super) const NO_MST_OFFSET: MstOffset = MstOffset(u32::MAX);

/// Sentinel owner/entry index indicating absence or end of an intrusive hash collision chain.
pub(super) const NO_OWNER_IDX: OwnerIdx = OwnerIdx(u32::MAX);

/// Sentinel link index terminating a multi-entry sibling bucket build chain.
pub(super) const NO_SIB_LINK: SibLinkIdx = SibLinkIdx(u32::MAX);

/// Transparent VM register index.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct RegIdx(pub(super) u8);

/// Transparent VM sub-block instruction length.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct SubLen(pub(super) u16);

/// Transparent VM program-counter index stored in continuation frames.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct PcPos(pub(super) u16);

/// Transparent index into `VmProgram::joins`.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct JoinIdx(pub(super) u16);

/// Transparent 64-bit sibling/descendant key hash bucket key.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) struct KeyHash(pub(super) u64);

/// Transparent signed integer scalar used in sibling keys and pushed join comparisons.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(super) struct KeyNum(pub(super) i64);

/// Transparent owned float canonical key text for pushed join comparisons.
#[repr(transparent)]
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct FloatKeyText(pub(super) String);

/// Transparent borrowed float canonical key bytes for hashing and NaN detection.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct FloatKeyBytes<'a>(pub(super) &'a [u8]);

/// Transparent reusable encoded tuple key byte buffer for `CheckTupleSet`.
#[repr(transparent)]
#[derive(Debug)]
pub(super) struct TupleKeyBuf(pub(super) Vec<u8>);

/// Transparent reusable front-coded suffix byte storage for ordered sibling prefixes.
#[repr(transparent)]
#[derive(Debug)]
pub(super) struct SuffixByteBuf(pub(super) Vec<u8>);

/// Transparent single ASCII byte value for bitmap membership checks.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct MatcherAsciiByte(pub(super) u8);

/// Transparent borrowed 128-bit ASCII bitmap for single-byte regex class lookup.
#[repr(transparent)]
#[derive(Clone, Copy)]
pub(super) struct AsciiBitmap<'a>(pub(super) &'a [u64; 2]);

/// Transparent borrowed slice of exact byte-word literals for `local::word_list_matches`.
#[repr(transparent)]
#[derive(Clone, Copy)]
pub(super) struct LiteralWordSet<'a>(pub(super) &'a [Box<[u8]>]);

/// Dense per-session structural identifier for a concrete stop AST node.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) struct StopNodeId(pub(super) u32);

/// Per-shard stop-region identifier applicable to direct descendants of an owner.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) struct StopRegionId(pub(super) u32);

/// Structural tree depth (`base_ancestors.len() + extra_ancestors.len()`).
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(super) struct TreeDepth(pub(super) u32);

/// Shard-local grammar preorder enter/exit ordinal.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(super) struct PreorderPos(pub(super) u32);

/// Index into `DescKeyIndex::anc_pool`.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) struct AncPoolIdx(pub(super) u32);

/// Index into `DescKeyIndex::owners`, `EdgeShardList::entries`, `stop_nodes`, or `cands`.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) struct OwnerIdx(pub(super) u32);

/// Index into `DescKeyCache::slots` stored in compact shard entries.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) struct ShardSlotIdx(pub(super) u32);

/// Start offset in `DescKeyIndex::bucket_mst_starts`.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) struct MstOffset(pub(super) u32);

/// Index into `MatcherState::memo_nodes`.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) struct MemoNodeIdx(pub(super) u32);

/// Count of matching ancestors for one `AncCountQuery`.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(super) struct AncCount(pub(super) u32);

/// Offset into `owner_abs_anc_counts` or `build_frame_abs`.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct AbsCountOff(pub(super) u32);

/// Monotonic build generation counter assigned when any key-index slot is populated.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(super) struct BuildGen(pub(super) u64);

/// Active index-build nesting depth or pinned-slot counter.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct BuildDepth(pub(super) u16);

/// Geometric upward-escalation exponent for shard expansion.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct ExpansionExp(pub(super) u8);

/// Monotonic diagnostic/proof work step counter.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct WorkSteps(pub(super) u64);

/// Compact 32-bit CSR span start or count.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct SpanPos(pub(super) u32);

/// Intrusive posting link index in `SiblingKeyCache::build_links`.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct SibLinkIdx(pub(super) u32);

/// Header index in `SiblingKeyCache::build_heads` or `DescKeyCache::build_multi_heads`.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct BucketHeadIdx(pub(super) u32);

/// Active shard count tracked per tree depth.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct ShardCount(pub(super) u32);

/// Sum of base ancestor counts paired with the number of counter reads performed.
#[derive(Clone, Copy)]
pub(super) struct BaseCountSum {
    pub(super) sum: AncCount,
    pub(super) steps: WorkSteps,
}

/// Tree depth paired with an interned `StopNodeId` in `StopPathCache::stops`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct StopDepthEntry {
    pub(super) depth: Count,
    pub(super) stop_id: StopNodeId,
}

/// Composite key `(edge, node)` for per-file memoization tables.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) struct EdgeNodeKey {
    pub(super) edge: EdgeId,
    pub(super) node: NodeIdentity,
}

/// Memoized probe outcome paired with its interned `memo_nodes` index.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct MemoProbeEntry {
    pub(super) node_idx: MemoNodeIdx,
    pub(super) outcome: Flag,
}

/// Visited ancestor-chain entry recorded during one ancestor walk.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct AncChainEntry<Node> {
    pub(super) id: NodeIdentity,
    pub(super) node: Node,
}

/// Structural stop-boundary scope isolating disjoint subtree shards from crossing `spec.stops`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) enum StopScopeKey {
    WholeFile,
    TopLevel,
    InsideStop(StopNodeId),
}

/// Composite key `(edge, scope)` for `DescKeyCache::slot_lookup`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) struct EdgeScopeKey {
    pub(super) edge: EdgeId,
    pub(super) scope: StopScopeKey,
}

/// Composite key `(hash, stop_region)` for `DescKeyIndex::buckets`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) struct DescBucketKey {
    pub(super) hash: KeyHash,
    pub(super) stop_region: StopRegionId,
}

/// Depth-disambiguated structural hash key for O(1) owner, shard-root, and stop-node lookup.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) struct OwnerKey {
    pub(super) start: Offset,
    pub(super) end: Offset,
    pub(super) kind: KindBits,
    pub(super) depth: TreeDepth,
}

/// Optional active root node tracked by `MatcherState`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum RootNode<Node> {
    Unset,
    Bound(Node),
}

/// Control-flow signal returned by VM opcode execution.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum MatchFlow {
    Continue,
    Stop,
}

/// Work remaining after the child kind has matched.
pub(super) enum ChildMatch<'a> {
    Bind,
    Kind,
    Fact(&'a CompiledFactTest),
}

/// Step outcome returned by `AxisSession` candidate evaluation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum AxisStep {
    More,
    Done,
    Abort,
    PropagateStop,
}

/// Ancestor navigation mode (`parent`, `nearest`, `ancestor`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum AncMode {
    Parent,
    Nearest,
    Ancestor,
}

/// Ancestor axis query parameters bundled cleanly for `exec_anc_axis`.
#[derive(Clone, Copy)]
pub(super) struct AncAxisQuery<'a> {
    pub(super) kinds: KindSpec<'a>,
    pub(super) stops: &'a [KindBits],
    pub(super) mode: AncMode,
    pub(super) anc: AncScope,
    pub(super) memo_id: EdgeId,
}

/// Worklist item for iterative `through` wrapper unwrapping (zero per-call heap allocation).
#[derive(Clone, Copy)]
pub(super) enum ThroughWorkItem<Node> {
    EnterAnc(AncestorFrame<Node>),
    Visit { node: Node, facts: NodeFacts },
    LeaveAnc,
}

/// Worklist item for iterative preorder descendant DFS (zero recursion).
#[derive(Clone, Copy)]
pub(super) enum DescWorkItem<Node> {
    Visit(Node),
    Leave,
}

/// Projected span, identity, and field ordinal for a candidate.
#[derive(Clone, Copy)]
pub(super) struct CandMeta {
    pub(super) span: ByteSpan,
    pub(super) id: NodeIdentity,
    pub(super) fi: Count,
}

/// Outcome of looking up a bound capture slot in `MatcherState::slots`.
#[derive(Clone, Copy)]
pub(super) enum BoundSlotLookup<Node> {
    Absent,
    Found(BoundSlot<Node>),
}

/// Owned exact sibling key compared during `EndSub` verification (zero wildcard fallback).
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum EdgeKeyOwned {
    SourceSpan(ByteSpan),
    Number(KeyNum),
    Text(CompactString),
    Float {
        key: FloatKeyText,
        precision: FloatPrecision,
    },
    Expr(ExpressionKey),
}

/// Active exact key filter pushed onto `MatcherState::key_stack`.
#[derive(Debug)]
pub(super) struct ActiveKeyFilter {
    pub(super) depth: Count,
    pub(super) sibling: Count,
    pub(super) property: MatchProperty,
    pub(super) wanted: EdgeKeyOwned,
}

/// Saved ancestor-stack delta for restoring ancestors across `Stream` continuations.
#[derive(Clone, Copy)]
pub(super) enum AncDelta {
    Unchanged,
    Pushed {
        saved_extra_len: Count,
    },
    Truncated {
        saved_base_len: Count,
        ne: Count,
        tail_start: Count,
        tail_len: Count,
    },
}

/// Target key-index cache populated by `EndFrame::CollectKeys`.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum KeyCacheTarget {
    Sibling,
    Descendant,
}

/// Active `CollectKeys` index-building slot watermark (skipping outer-slot joins/filters).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum CollectKeysBase {
    Inactive,
    Active(Count),
}

/// Active continuation frame on the VM continuation stack.
#[derive(Clone, Copy)]
pub(super) enum EndFrame {
    Emit,
    Probe {
        hit: Flag,
    },
    Stream {
        cont_pc: Count,
        anc_delta: AncDelta,
        cand_hit: Flag,
        restore_ckb: CollectKeysBase,
        saved_anc_counts: Count,
    },
    Collect {
        base_slot_len: Count,
        cand_hit: Flag,
    },
    CollectKeys {
        target: KeyCacheTarget,
        base_slot_len: Count,
        sibling: Count,
        property: MatchProperty,
        idx: Count,
        kslot: Count,
        stop_region: StopRegionId,
        build_gen: BuildGen,
    },
}

/// Full-list address of a significant lexical token.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct TokenLocation {
    pub(super) position: Count,
    pub(super) ordinal: Count,
}

/// Half-open interval in the file's contiguous token locations.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct SignificantOrdinalRange {
    pub(super) start: Count,
    pub(super) end: Count,
}

/// Cached root-token selection state for `MatcherState::root_tokens`.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum RootTokenState {
    Empty,
    Cached(TokenSelection),
}

/// Active backing storage for `BoundSlotsBuf`.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum SlotsBacking {
    Inline,
    Heap,
}

/// Borrowed descendant DFS configuration.
#[derive(Clone, Copy)]
pub(super) struct DescCtx<'a> {
    pub(super) element: MatchElement,
    pub(super) kinds: &'a KindFilter,
    pub(super) selection: TokenSelection,
    pub(super) stops: &'a [KindBits],
    pub(super) skip_mask: KindMask,
    pub(super) min_end_req: Offset,
    pub(super) max_start_allowed: Offset,
}

/// Hashed sibling/descendant key for O(1) bucket lookup (zero wildcard fallback).
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum HashedKey {
    One(KeyHash),
    Two(KeyHash, KeyHash),
}

/// Outcome of probing a keyed sibling property on a bound slot.
pub(super) enum MatchKeyProbe<T> {
    Absent,
    Present(T),
}

/// Value read from a candidate or bound slot during a pushed join comparison.
pub(super) enum JoinVal<'a> {
    Num(KeyNum),
    Bytes(SourceBytes<'a>),
    Compact(CompactString),
    Float {
        key: FloatKeyText,
        precision: FloatPrecision,
    },
    Expr(ExpressionKey),
}

/// Outcome of reading a join comparison value.
pub(super) enum JoinValFound<'a> {
    Absent,
    Found(JoinVal<'a>),
}

/// Explicit iterative DFS step for single-pass `skip_mask`-pruned subtree indexing.
#[derive(Clone, Copy)]
pub(super) enum DescDfsStep<Node> {
    Enter(Node),
    Leave,
}

/// One compact 8-byte parent-linked ancestor entry in `DescKeyIndex::anc_pool`.
#[derive(Clone, Copy, Debug)]
pub(super) struct CachedAncNode {
    pub(super) owner_idx: OwnerIdx,
    pub(super) parent: AncPoolIdx,
}

/// One compact candidate descendant AST entry stored in a `DescKeyIndex` shard.
#[derive(Clone, Copy)]
pub(super) struct CachedDescNode<Node> {
    pub(super) node: Node,
    pub(super) start: Offset,
    pub(super) enter: PreorderPos,
    pub(super) anc_head: AncPoolIdx,
}

/// Recorded interior ancestor inside a shard that contains at least one matching candidate.
#[derive(Clone, Copy)]
pub(super) struct OwnerInterval<Node> {
    pub(super) node: Node,
    pub(super) kind: KindBits,
    pub(super) next_same_key: OwnerIdx,
    pub(super) enter: PreorderPos,
    pub(super) exit: PreorderPos,
    pub(super) stop_region: StopRegionId,
    pub(super) abs_off: AbsCountOff,
}

/// Interned stop-boundary node entry distinguishing distinct same-span stop nodes by exact `Node` equality.
#[derive(Clone, Copy)]
pub(super) struct StopNodeEntry<Node> {
    pub(super) node: Node,
    pub(super) next_same_key: OwnerIdx,
}

/// Incremental per-`EdgeId` ancestor-path cache avoiding Θ(D²) stop scans across nested non-stop owners.
pub(super) struct StopPathCache<Node> {
    pub(super) path: Vec<Node>,
    pub(super) stops: Vec<StopDepthEntry>,
}

/// Registered subtree shard descriptor stored per `(EdgeId, StopScopeKey)` in `EdgeShardList::entries`.
#[derive(Clone, Copy)]
pub(super) struct ShardEntry<Node> {
    pub(super) root_node: Node,
    pub(super) root_span: ByteSpan,
    pub(super) root_depth: TreeDepth,
    pub(super) parent_node: RootNode<Node>,
    pub(super) slot_idx: ShardSlotIdx,
    pub(super) expansion_exp: ExpansionExp,
    pub(super) next_same_key: OwnerIdx,
    pub(super) active: Flag,
}

/// Inline storage for the first registered shard entry (zero heap allocations in the common single-shard case).
#[derive(Clone, Copy)]
pub(super) enum FirstShardEntry<Node> {
    Empty,
    Inline {
        key: OwnerKey,
        entry: ShardEntry<Node>,
    },
    Spilled,
}

/// Compact 16-byte hash bucket descriptor inside a `DescKeyIndex` shard (zero per-bucket `Vec`).
#[derive(Clone, Copy, Debug)]
pub(super) enum DescBucketRef {
    One(Count),
    Span {
        start: SpanPos,
        len: SpanPos,
        mst_off: MstOffset,
    },
}

/// Build-time posting entry recording one multi-bucket candidate in exact ascending grammar preorder.
#[derive(Clone, Copy, Debug)]
pub(super) struct BuildBucketLink {
    pub(super) head_idx: BucketHeadIdx,
    pub(super) cand_idx: OwnerIdx,
}

/// Build-time header tracking one multi-entry `(KeyHash, stop_region)` bucket before CSR sealing.
#[derive(Clone, Copy, Debug)]
pub(super) struct BuildMultiHead {
    pub(super) key: DescBucketKey,
    pub(super) len: SpanPos,
    pub(super) last_cand: OwnerIdx,
    pub(super) write_pos: SpanPos,
    pub(super) written: SpanPos,
    pub(super) prev_start: Offset,
    pub(super) non_monotonic: Flag,
}

/// Active open ancestor frame pushed onto `DescKeyCache::build_open_stack` during `build_desc_index`.
#[derive(Clone, Copy)]
pub(super) struct BuildOpenFrame<Node> {
    pub(super) node: Node,
    pub(super) start: Offset,
    pub(super) end: Offset,
    pub(super) depth: TreeDepth,
    pub(super) enter: PreorderPos,
    pub(super) kind: KindBits,
    pub(super) anc_pool_idx: AncPoolIdx,
    pub(super) child_stop: StopRegionId,
    pub(super) prev_stop: StopRegionId,
    pub(super) owner_idx: OwnerIdx,
    pub(super) abs_off: AbsCountOff,
}

/// Minimal materialization state needed to append a matched candidate and its open owners into `slots[dslot]`.
#[derive(Clone, Copy)]
pub(super) struct CandMatSpec {
    pub(super) dslot: Count,
    pub(super) track_anc_pool: Flag,
    pub(super) anc_depth: DescAncDepth,
    pub(super) track_counts: Flag,
    pub(super) query_len: Count,
    pub(super) open_base: Count,
    pub(super) abs_base: Count,
}

/// Pending `KeyedNested` descendant candidate awaiting its first `EndFrame::CollectKeys` hit.
#[derive(Clone, Copy)]
pub(super) struct PendingNestedCand<Node> {
    pub(super) mat: CandMatSpec,
    pub(super) node: Node,
    pub(super) start: Offset,
    pub(super) enter: PreorderPos,
    pub(super) materialized: OwnerIdx,
}

/// Lifetime-free buffers recycled across files from `DescKeyIndex` slots.
#[derive(Debug)]
pub(super) struct RecycledDescSlot {
    pub(super) anc_pool: Vec<CachedAncNode>,
    pub(super) owner_lookup: FxHashMap<OwnerKey, OwnerIdx>,
    pub(super) cand_abs_anc_counts: Vec<AncCount>,
    pub(super) owner_abs_anc_counts: Vec<AncCount>,
    pub(super) buckets: FxHashMap<DescBucketKey, DescBucketRef>,
    pub(super) bucket_preorder: Vec<Count>,
    pub(super) bucket_mst_starts: Vec<Offset>,
}

/// Lifetime-free maps recycled across files from `EdgeShardList` entries.
#[derive(Debug)]
pub(super) struct RecycledEdgeList {
    pub(super) root_to_entry: FxHashMap<OwnerKey, OwnerIdx>,
    pub(super) depth_counts: BTreeMap<TreeDepth, ShardCount>,
}

/// Collector snapshot end boundary pairing `snap_slots` length with the live `anc_pool` watermark.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct SnapEnd {
    pub(super) slots_end: Count,
    pub(super) anc_end: Count,
}

/// Offsets saved before a parent first needs an ordered projection.
pub(super) struct PrefixFrame<Node> {
    pub(super) depth: Count,
    pub(super) parent: Node,
    pub(super) base: Count,
    pub(super) records: Count,
    pub(super) bytes: Count,
}

/// Candidate at a previously unseen sibling or a historical record.
pub(super) struct PrefixCandidate<Node> {
    pub(super) pos: Count,
    pub(super) node: Node,
}

/// Columns of the active name projections.
pub(super) struct PrefixHistory {
    pub(super) records: Vec<PrefixRecord>,
    pub(super) suffixes: SuffixByteBuf,
}

/// One record in a front-coded, monotone sequence of local names.
#[derive(Clone, Copy)]
pub(super) struct PrefixRecord {
    pub(super) end: Count,
    pub(super) common: Count,
    pub(super) start: Count,
    pub(super) stop: Count,
}

/// One build-time intrusive posting link for a sibling bucket with 3+ items.
#[derive(Clone, Copy, Debug)]
pub(super) struct SibBuildLink {
    pub(super) cand_idx: Count,
    pub(super) next: SibLinkIdx,
}

/// Build-time header tracking a multi-entry (3+) sibling bucket prior to CSR sealing.
#[derive(Clone, Copy, Debug)]
pub(super) struct SibBuildHead {
    pub(super) key: KeyHash,
    pub(super) first: Count,
    pub(super) second: Count,
    pub(super) head: SibLinkIdx,
    pub(super) tail: SibLinkIdx,
    pub(super) len: SpanPos,
    pub(super) last_idx: Count,
}

/// Cache key identifying a `(parent_node, edge_id, mode)` sibling hash index.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct SiblingIndexTag<Node> {
    pub(super) owner: RootNode<Node>,
    pub(super) edge: EdgeId,
    pub(super) granularity: DirectItemsGranularity,
}

/// Copy-only bucket descriptor for a hashed sibling key (zero per-bucket heap allocations).
#[derive(Clone, Copy, Debug)]
pub(super) enum SiblingBucket {
    One(Count),
    Two([Count; 2]),
    Building { head_idx: BucketHeadIdx },
    Span { start: SpanPos, len: SpanPos },
}

/// Result of selecting a slot in `SiblingKeyCache`.
#[derive(Clone, Copy)]
pub(super) struct SlotSelect {
    pub(super) idx: Count,
    pub(super) hit: Flag,
}

/// Cardinality bound unpacked from `AxisExec::ProbeCount`/`ProbeMoreThan`/`CollectCount`/`CollectMoreThan`.
#[repr(transparent)]
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) struct MatchLimit(pub(super) u32);

/// Outcome of a join comparison when an operand may be undefined.
#[derive(Clone, Copy)]
pub(super) enum JoinCompareOutcome {
    Undefined,
    Ordered(Ordering),
}

/// Optional candidate index peeked from one sibling bucket cursor.
#[derive(Clone, Copy)]
pub(super) enum PeekIdx {
    None,
    Some(Count),
}

/// Next candidate index peeked from a descendant bucket cursor.
#[derive(Clone, Copy)]
pub(super) enum PeekDescIdx {
    None,
    Some(Count),
}

/// Outcome of querying the Merge-Sort Tree for the next qualifying candidate.
#[derive(Clone, Copy)]
pub(super) enum MstNext {
    None,
    Found { pos: Count, cand_idx: Count },
}

/// Scan direction for Merge-Sort Tree and bucket-cursor traversal.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum MstScanDir {
    Forward,
    Reverse,
}

/// Stack frame for iterative Merge-Sort Tree descent.
#[derive(Clone, Copy)]
pub(super) struct MstStackFrame {
    pub(super) lvl: Count,
    pub(super) left: Count,
}

/// Typed lookup verdict for ordered sibling prefix scans.
#[derive(Clone, Copy)]
pub(super) enum PrefixLookup<T> {
    Absent,
    Found(T),
}
