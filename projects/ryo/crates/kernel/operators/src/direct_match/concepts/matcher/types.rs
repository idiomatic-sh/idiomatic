//! Passive data types and reusable per-file scratch buffers for the flat register VM matcher.

use super::constants::{DIRECT_ITEMS_SLOTS, SIBLING_INDEX_SLOTS};
use crate::direct_match::concepts::vm_ir::ops::VmProgram;
use crate::direct_match::concepts::vm_ir::schema::{
    AncScope, AxisExec, EdgeId, KindFilter, KindSpec,
};
use crate::direct_match::schema::internal::{AncCountQuery, MAX_VM_REGS, SlotAncCount};
use crate::direct_match::schema::{
    BoundSlot, ClauseId, MatcherTiming, Nanos, NodeIdentity, SourceBytes, StructuralHit,
};
use crate::direct_walk::schema::AncestorFrame;
use compact_str::CompactString;
use rustc_hash::FxHashMap;
use ryo_language::walk::concepts::syntax_stream::schema::{ExpressionKey, FloatPrecision};
use ryo_language::walk::concepts::syntax_tree::schema::{
    KindMask, NodeFacts, SyntaxToken, TokenSelection,
};
use ryo_language::{ByteSpan, Count, FieldCode, Flag, KindBits};
use ryo_plan::pattern_plan::types::{MatchElement, MatchProperty};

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

/// Per-node borrowed traversal context slices (pure data, zero dependencies).
#[derive(Debug)]
pub struct NodeStep<'a, Node> {
    /// Original UTF-8 source bytes.
    pub source: SourceBytes<'a>,
    /// Lazily populated line-start offsets.
    pub line_starts: &'a mut Vec<Count>,
    /// Ancestors borrowed from `direct_walk`.
    pub base_ancestors: &'a [AncestorFrame<Node>],
    /// Extra ancestors pushed while descending.
    pub extra_ancestors: &'a mut Vec<AncestorFrame<Node>>,
    /// Source line tokens populated during `line` root evaluation (`prev`/`next` line axes).
    pub line_tokens: &'a [SyntaxToken],
    /// Granular per-concept matcher timing adapter (`Unobserved` has zero overhead).
    pub timing: MatcherTiming<'a>,
}

/// Transparent VM register index.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct RegIdx(
    /// Zero-based register slot index.
    pub(super) u8,
);

/// Transparent VM sub-block instruction length.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct SubLen(
    /// Number of VM instructions in the sealed sub-block.
    pub(super) u16,
);

/// Transparent VM program-counter index stored in continuation frames.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct PcPos(
    /// Instruction index of the matching `EndSub` opcode.
    pub(super) u16,
);

/// Transparent index into `VmProgram::joins`.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct JoinIdx(
    /// Zero-based index into `VmProgram::joins`.
    pub(super) u16,
);

/// Transparent 64-bit sibling-key hash bucket key.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) struct KeyHash(
    /// 64-bit `FxHash` digest of the sibling join key.
    pub(super) u64,
);

/// Transparent signed integer scalar used in sibling keys and pushed join comparisons.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(super) struct KeyNum(
    /// Signed 64-bit integer scalar value.
    pub(super) i64,
);

/// Transparent owned float canonical key text for pushed join comparisons.
#[repr(transparent)]
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct FloatKeyText(
    /// Canonical sortable floating-point key string.
    pub(super) String,
);

/// Optional monotonic nanosecond timestamp recorded only when `MatcherTiming::Active`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum TimeStamp {
    /// Timing is disabled for this step.
    Unobserved,
    /// Captured start timestamp in nanoseconds.
    Recorded(Nanos),
}

/// Optional active root node tracked by `MatcherState`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum RootNode<Node> {
    /// No node is currently bound.
    Unset,
    /// Active bound AST node handle.
    Bound(Node),
}

/// Control-flow signal returned by VM opcode execution.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum MatchFlow {
    /// Continue exploring remaining candidates and branches.
    Continue,
    /// Stop exploring the current sub-block early.
    Stop,
}

/// Step outcome returned by `AxisSession` candidate evaluation.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum AxisStep {
    /// Request the next candidate from the axis iterator.
    More,
    /// Quantifier already satisfied; stop iterating and continue after axis.
    Done,
    /// Quantifier falsified; stop iterating and fail the axis.
    Abort,
    /// Downstream continuation requested an immediate stop.
    PropagateStop,
}

/// Ancestor axis query parameters bundled cleanly for `exec_anc_axis`.
#[derive(Clone, Copy)]
pub(super) struct AncAxisQuery<'a> {
    /// Allowed kind filter for matched ancestors.
    pub(super) kinds: KindSpec<'a>,
    /// Stop kinds that halt upward ancestor traversal.
    pub(super) stops: &'a [KindBits],
    /// Navigation mode (`Parent`, `Nearest`, or `Ancestor`).
    pub(super) mode: AncMode,
    /// Whether ancestor stack truncation must be tracked across continuations.
    pub(super) anc: AncScope,
    /// Memoization edge identifier (`EdgeId(0)` disables memoization).
    pub(super) memo_id: EdgeId,
}

/// Ancestor navigation mode (`parent`, `nearest`, `ancestor`).
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum AncMode {
    /// Inspect only the immediate enclosing parent.
    Parent,
    /// Inspect the closest enclosing ancestor matching `kinds`.
    Nearest,
    /// Inspect every enclosing ancestor matching `kinds`.
    Ancestor,
}

/// Worklist item for iterative preorder descendant DFS (zero recursion).
#[derive(Clone, Copy)]
pub(super) enum DescWorkItem<Node> {
    /// Strict descendant AST node awaiting preorder inspection and optional descent.
    Visit(Node),
    /// Pop the enclosing ancestor frame pushed when entering a descendant node.
    Leave,
}

/// Outcome of projecting a cached direct item into a VM candidate.
#[derive(Clone, Copy)]
pub(super) enum CandFound<Node> {
    /// Item did not match the requested `MatchElement`.
    Absent,
    /// Projected VM candidate.
    Found(Cand<Node>),
}

/// Outcome of looking up a bound capture slot in `MatcherState::slots`.
#[derive(Clone, Copy)]
pub(super) enum SlotLookup<Node> {
    /// No capture binding exists for the requested slot ordinal.
    Absent,
    /// Found capture binding for the requested slot ordinal.
    Found(BoundSlot<Node>),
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
        /// Zero-based field ordinal within filtered items.
        fi: Count,
        /// Zero-based token position within the owner's token list.
        pos: Count,
    },
}

/// Projected span, identity, and field ordinal for a candidate.
#[derive(Clone, Copy)]
pub(super) struct CandMeta {
    /// Candidate byte span in the source buffer.
    pub(super) span: ByteSpan,
    /// Candidate structural identity (span + kind).
    pub(super) id: NodeIdentity,
    /// Candidate field ordinal.
    pub(super) fi: Count,
}

/// Fixed-size VM register slot eliminating per-file heap allocation for the register file.
#[derive(Clone, Copy)]
pub(super) enum RegSlot<Node> {
    /// Register has not yet been written in the current derivation.
    Unset,
    /// Register holds a live AST node or token candidate.
    Bound(Cand<Node>),
}

/// Owned exact sibling key compared during `EndSub` verification (zero wildcard fallback).
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum EdgeKeyOwned {
    /// Exact byte span inside the file source buffer (zero heap allocation).
    SourceSpan(ByteSpan),
    /// Exact signed integer key.
    Number(KeyNum),
    /// Exact compact UTF-8 text key.
    Text(CompactString),
    /// Canonical floating-point ordering key with precision metadata.
    Float {
        /// Normalized sortable canonical float key string (`-0.0` normalized to `+0.0`, NaN rejected).
        key: FloatKeyText,
        /// Precision classification for single/double/inferred floats.
        precision: FloatPrecision,
    },
    /// Structural expression key compared via canonical `Compatibility`.
    Expr(ExpressionKey),
}

/// Active exact key filter pushed onto `MatcherState::key_stack`.
pub(super) struct ActiveKeyFilter {
    /// Continuation depth at which this key filter is checked.
    pub(super) depth: Count,
    /// Sibling capture slot ordinal holding the build-side candidate.
    pub(super) sibling: Count,
    /// Property extracted from `sibling` and compared against `wanted`.
    pub(super) property: MatchProperty,
    /// Expected exact key computed from the owner slot.
    pub(super) wanted: EdgeKeyOwned,
}

/// Saved ancestor-stack delta for restoring ancestors across `Stream` continuations.
#[derive(Clone, Copy)]
pub(super) enum AncDelta {
    /// Ancestor stack was not modified by this axis.
    Unchanged,
    /// Extra ancestors were pushed starting at `saved_extra_len`.
    Pushed {
        /// Length of `extra_ancestors` before entering the axis.
        saved_extra_len: Count,
    },
    /// Ancestor stack was truncated and its tail saved in `anc_save`.
    Truncated {
        /// Length of `orig_base` active before truncation.
        saved_base_len: Count,
        /// Retained prefix length of `extra_ancestors`.
        ne: Count,
        /// Start index of the saved `extra_ancestors` tail in `anc_save`.
        tail_start: Count,
        /// Number of saved frames in `anc_save`.
        tail_len: Count,
    },
}

/// Target key-index cache populated by `EndFrame::CollectKeys`.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum KeyCacheTarget {
    /// Populate `MatcherState::sibling_index`.
    Sibling,
    /// Populate `MatcherState::desc_index`.
    Descendant,
}

/// Active continuation frame on the VM continuation stack.
#[derive(Clone, Copy)]
pub(super) enum EndFrame {
    /// Top-level emit continuation (no sealed sub-block).
    Emit,
    /// Existential/cardinality probe frame tracking whether the candidate matched.
    Probe {
        /// Raised when the sub-block reached `EndSub`.
        hit: Flag,
    },
    /// Streaming continuation frame that resumes at `cont_pc` on every sub-block match.
    Stream {
        /// Program counter to resume after the sealed sub-block.
        cont_pc: Count,
        /// Ancestor stack restoration recipe before invoking `cont_pc`.
        anc_delta: AncDelta,
        /// Raised when at least one sub-block match occurred for the current candidate.
        cand_hit: Flag,
        /// Enclosing `CollectKeysBase` suspended during `StreamFirst` and restored at `cont_pc`.
        restore_ckb: CollectKeysBase,
        /// Snapshot position in `anc_query_save` holding the owner's `anc_query_counts`.
        saved_anc_counts: Count,
    },
    /// Snapshot-collecting continuation frame for `last` and counted quantifiers.
    Collect {
        /// Slot stack length prior to evaluating the candidate sub-block.
        base_slot_len: Count,
        /// Raised when at least one sub-block match occurred for the current candidate.
        cand_hit: Flag,
    },
    /// Index-building continuation frame collecting nested sibling or descendant keys.
    CollectKeys {
        /// Target key cache receiving hashed candidate indices.
        target: KeyCacheTarget,
        /// Slot stack length prior to evaluating the candidate sub-block.
        base_slot_len: Count,
        /// Sibling/descendant slot ordinal supplying the build-side key.
        sibling: Count,
        /// Property hashed into the target key index.
        property: MatchProperty,
        /// Candidate index in the parent direct-items or descendant candidate list.
        idx: Count,
        /// Exact target slot index in `SiblingKeyCache::slots` or `DescKeyCache::slots`.
        kslot: Count,
        /// Expected build generation verifying `kslot` was not overwritten.
        build_gen: u64,
    },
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
    },
}

/// Token granularity cached inside a `DirectItemsSlot`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum DirectItemsGranularity {
    /// Only direct AST child nodes are cached.
    NodesOnly,
    /// Direct AST child nodes interleaved with significant tokens.
    SignificantTokens,
    /// Direct AST child nodes interleaved with all tokens including trivia.
    AllTokens,
}

/// One slot in the direct-items LRU cache.
pub(super) struct DirectItemsSlot<Node> {
    /// Parent AST node whose direct children/tokens populate `items`.
    pub(super) owner: RootNode<Node>,
    /// Token granularity cached in `items`.
    pub(super) granularity: DirectItemsGranularity,
    /// Raised when `items` are monotonically non-decreasing by start offset.
    pub(super) sorted_by_start: Flag,
    /// Monotonic LRU tick of the most recent access.
    pub(super) last_used: u64,
    /// Cached direct child nodes and tokens.
    pub(super) items: Vec<CachedDirectItem<Node>>,
}

/// Direct-items LRU cache owned by `MatcherState`.
pub(super) struct DirectItemsCache<Node> {
    /// Fixed-size array of LRU cache slots.
    pub(super) slots: [DirectItemsSlot<Node>; DIRECT_ITEMS_SLOTS],
    /// Monotonic LRU access counter.
    pub(super) lru_tick: u64,
}

/// Cache key identifying a `(parent_node, edge_id, mode)` sibling hash index.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct SiblingIndexTag<Node> {
    /// Parent AST node owning the sibling list.
    pub(super) owner: RootNode<Node>,
    /// Compiled edge identifier distinguishing key definitions.
    pub(super) edge: EdgeId,
    /// Direct-items granularity under which item indices were computed.
    pub(super) granularity: DirectItemsGranularity,
}

/// Bucket storage for a hashed sibling key.
pub(super) enum SiblingBucket {
    /// Exactly one sibling item index hashes to this bucket.
    One(Count),
    /// Multiple sibling item indices hash to this bucket.
    Many(Vec<Count>),
}

/// One slot in the sibling key hash LRU cache.
pub(super) struct SiblingKeyIndex<Node> {
    /// Tag identifying which parent, edge, and mode built this index.
    pub(super) tag: SiblingIndexTag<Node>,
    /// Hash buckets mapping `KeyHash` to direct-item indices.
    pub(super) buckets: FxHashMap<KeyHash, SiblingBucket>,
    /// Raised when at least two items share a hash bucket.
    pub(super) has_any_duplicate: Flag,
    /// Monotonic LRU tick of the most recent access.
    pub(super) last_used: u64,
    /// Monotonic build generation incremented whenever this slot is populated.
    pub(super) build_gen: u64,
    /// Active `build_sibling_index` nesting depth pinning this slot against eviction.
    pub(super) build_depth: u16,
}

/// Result of selecting a slot in `SiblingKeyCache`.
#[derive(Clone, Copy)]
pub(super) struct SlotSelect {
    /// Index of the selected slot in `SiblingKeyCache::slots`.
    pub(super) idx: Count,
    /// Raised when the selected slot already matched the requested tag.
    pub(super) hit: Flag,
}

/// Sibling key hash LRU cache owned by `MatcherState`.
pub(super) struct SiblingKeyCache<Node> {
    /// Fixed-size array of sibling hash index slots.
    pub(super) slots: [SiblingKeyIndex<Node>; SIBLING_INDEX_SLOTS],
    /// Monotonic LRU access counter.
    pub(super) lru_tick: u64,
    /// Monotonic build generation counter assigned when any slot is populated.
    pub(super) next_gen: u64,
}

/// Cache key identifying a `(owner_node, edge_id)` descendant hash index.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct DescIndexTag<Node> {
    /// Subtree root AST node owning the descendant index.
    pub(super) owner: RootNode<Node>,
    /// Hashable structural identity `(start, end, kind)` of `owner` for O(1) lookup.
    pub(super) owner_id: NodeIdentity,
    /// Compiled edge identifier distinguishing stops, `skip_mask`, kinds, property, and ancestor scope.
    pub(super) edge: EdgeId,
}

/// O(1) lookup entry in `DescKeyCache::slot_lookup` handling rare same-identity wrapper collisions.
pub(super) enum DescLookupEntry {
    /// Single cached slot index in `DescKeyCache::slots`.
    One(usize),
    /// Multiple distinct `Node` handles sharing the same `(NodeIdentity, EdgeId)`.
    Many(Vec<usize>),
}

/// Sentinel parent index indicating the root of a relative ancestor chain in `DescKeyIndex::anc_pool`.
pub(super) const NO_ANC_PARENT: u32 = u32::MAX;

/// One node in the O(N) parent-linked relative ancestor tree stored in `DescKeyIndex::anc_pool`.
#[derive(Clone, Copy)]
pub(super) struct CachedAncNode<Node> {
    /// Enclosing AST node frame at this depth.
    pub(super) frame: AncestorFrame<Node>,
    /// Parent entry index in `DescKeyIndex::anc_pool`, or `NO_ANC_PARENT` at the root.
    pub(super) parent: u32,
}

/// Active `CollectKeys` index-building slot watermark (skipping outer-slot joins/filters).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum CollectKeysBase {
    /// Normal VM execution (evaluate every join and axis).
    Inactive,
    /// Cacheable `CollectKeys` build whose inner slots start at `Count`.
    Active(Count),
}

/// One candidate descendant AST node stored in a `DescKeyIndex` with its parent-linked ancestor head.
#[derive(Clone, Copy)]
pub(super) struct CachedDescNode<Node> {
    /// Matched descendant AST node handle.
    pub(super) node: Node,
    /// Cached descendant node facts (kind, field, span, operator tag).
    pub(super) facts: NodeFacts,
    /// Head index into `DescKeyIndex::anc_pool` (`NO_ANC_PARENT` when `AncScope::None`).
    pub(super) anc_head: u32,
}

/// One slot in the non-evicting per-file descendant key hash cache.
pub(super) struct DescKeyIndex<Node> {
    /// Tag identifying which subtree owner and edge built this index.
    pub(super) tag: DescIndexTag<Node>,
    /// Preorder list of candidate descendant nodes indexed in this slot.
    pub(super) cands: Vec<CachedDescNode<Node>>,
    /// O(N) parent-linked pool of relative ancestor frames when `AncScope::Track`.
    pub(super) anc_pool: Vec<CachedAncNode<Node>>,
    /// Flat relative `AncCountQuery` counts per candidate (stride = `anc_count_queries.len()`).
    pub(super) cand_anc_counts: Vec<u32>,
    /// Hash buckets mapping `KeyHash` to candidate indices sorted ascending by `(span.start, cand_idx)`.
    pub(super) buckets: FxHashMap<KeyHash, SiblingBucket>,
    /// Deterministic insertion-ordered list of hash keys whose bucket holds multiple candidates.
    pub(super) multi_bucket_keys: Vec<KeyHash>,
    /// Monotonic build generation incremented whenever this slot is populated.
    pub(super) build_gen: u64,
    /// Active `build_desc_index` nesting depth pinning this slot.
    pub(super) build_depth: u16,
}

/// Growable per-file descendant key hash index map owned by `MatcherState` (zero LRU eviction).
pub(super) struct DescKeyCache<Node> {
    /// Built descendant hash index slots retained for the duration of one file walk.
    pub(super) slots: Vec<DescKeyIndex<Node>>,
    /// O(1) lookup from `(owner_id, edge)` to slot index(es) in `slots`.
    pub(super) slot_lookup: FxHashMap<(NodeIdentity, EdgeId), DescLookupEntry>,
    /// Monotonic build generation counter assigned when any slot is populated.
    pub(super) next_gen: u64,
    /// Number of slots currently pinned (`build_depth > 0`).
    pub(super) active_pinned: u16,
    /// Peak simultaneously pinned slots observed during this per-file session.
    pub(super) peak_pinned: u16,
    /// Total candidate entries inspected during keyed descendant bucket probes in this session.
    pub(super) probe_visits: u64,
    /// Total `anc_pool` parent links traversed during keyed descendant ancestor restoration.
    pub(super) anc_walk_steps: u64,
}

/// Cached root-token selection state for `MatcherState::root_tokens`.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum RootTokenState {
    /// Root tokens have not been loaded for the current visited node.
    Empty,
    /// Root tokens are cached under the recorded `TokenSelection`.
    Cached(TokenSelection),
}

/// Reusable per-file VM state owned by `MatcherSessionService` (zero per-node allocations).
pub(super) struct MatcherState<Node> {
    /// Currently visited root AST node for root-token caching.
    pub(super) root_node: RootNode<Node>,
    /// Cached direct tokens of `root_node`.
    pub(super) root_tokens: Vec<SyntaxToken>,
    /// Selection granularity currently cached in `root_tokens`.
    pub(super) root_tokens_state: RootTokenState,
    /// Whether root-token caching is enabled for the current node.
    pub(super) cache_root_tokens: RootTokenCache,
    /// LRU cache of keyed sibling hash indices.
    pub(super) sibling_index: SiblingKeyCache<Node>,
    /// LRU cache of keyed descendant hash indices.
    pub(super) desc_index: DescKeyCache<Node>,
    /// Reusable scratch buffer for child/field AST node lists.
    pub(super) nodes_buf: Vec<Node>,
    /// Reusable scratch buffer for lexical token lists.
    pub(super) toks_buf: Vec<SyntaxToken>,
    /// Reusable scratch buffer for sibling direct-item slices.
    pub(super) sib_scratch: Vec<CachedDirectItem<Node>>,
    /// Reusable per-field child ordinal counter used while populating direct-items slots.
    pub(super) field_counts: FxHashMap<FieldCode, usize>,
    /// LRU cache of direct child/token lists.
    pub(super) direct_items: DirectItemsCache<Node>,
    /// Flat inline register file holding active VM candidates (zero heap allocation).
    pub(super) regs: [RegSlot<Node>; MAX_VM_REGS],
    /// Stack of bound capture slots for the active derivation path.
    pub(super) slots: Vec<BoundSlot<Node>>,
    /// Continuation frame stack parallel to `cont_end_pc`.
    pub(super) conts: [EndFrame; MAX_VM_REGS],
    /// Expected `EndSub` program counter for each continuation depth.
    pub(super) cont_end_pc: [PcPos; MAX_VM_REGS],
    /// Current active depth of `conts` and `cont_end_pc`.
    pub(super) cont_depth: Count,
    /// Flattened slot snapshots captured by `EndFrame::Collect`.
    pub(super) snap_slots: Vec<BoundSlot<Node>>,
    /// End indices into `snap_slots` delimiting each captured snapshot.
    pub(super) snap_ends: Vec<Count>,
    /// Stack of active exact sibling key filters verified at `EndSub`.
    pub(super) key_stack: Vec<ActiveKeyFilter>,
    /// Active `CollectKeys` outer-slot skip watermark during cacheable key-index construction.
    pub(super) collect_keys_base: CollectKeysBase,
    /// Scratch stack for saving/restoring `extra_ancestors` across continuations.
    pub(super) anc_save: Vec<AncestorFrame<Node>>,
    /// Flat per-root pool of precomputed `SlotAncCount` values referenced by `AncKindsRef` (O(1) per capture).
    pub(super) anc_pool: Vec<SlotAncCount>,
    /// Peak `anc_pool.len()` observed during this session (for O(D) linear storage verification).
    pub(super) anc_pool_peak: usize,
    /// Live O(1) incremental ancestor counts for each `AncCountQuery` of the active clause.
    pub(super) anc_query_counts: Vec<u32>,
    /// Stack of saved `anc_query_counts` snapshots across axis continuations and DFS walks.
    pub(super) anc_query_save: Vec<u32>,
    /// Memoization table for ancestor probe outcomes keyed by `(edge_id, node_identity)`.
    pub(super) anc_probe_memo: FxHashMap<(EdgeId, NodeIdentity), (Node, Flag)>,
    /// Memoization table for enclosing ancestor/nearest chain outcomes keyed by `(edge_id, node_identity)`.
    pub(super) anc_chain_memo: FxHashMap<(EdgeId, NodeIdentity), (Node, Flag)>,
    /// Reusable bounded scratch stack recording visited frames during one ancestor-chain walk.
    pub(super) anc_chain_scratch: Vec<(NodeIdentity, Node)>,
    /// Reusable bounded iterative DFS worklist stack for `descendant` traversal.
    pub(super) desc_stack: Vec<DescWorkItem<Node>>,
    /// Negative memoization table for semantic edge probes.
    pub(super) sem_neg_memo: FxHashMap<(EdgeId, NodeIdentity), Node>,
    /// Reusable encoded tuple key scratch buffer for `CheckTupleSet`.
    pub(super) tuple_buf: Vec<u8>,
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
    /// Raised when any downstream predicate reads captured field indices.
    pub(super) uses_index: Flag,
    /// Deduplicated `ancestor_count(slot, kinds)` specifications for this clause.
    pub(super) anc_count_queries: &'a [AncCountQuery],
    /// Output sink accumulating surviving structural hits.
    pub(super) hits: &'a mut Vec<StructuralHit<Node>>,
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

/// Borrowed descendant DFS configuration.
#[derive(Clone, Copy)]
pub(super) struct DescCtx<'a> {
    /// Target element kind (`Node`, `Token`, or `Element`).
    pub(super) element: MatchElement,
    /// Allowed kind filter for yielded descendants.
    pub(super) kinds: &'a KindFilter,
    /// Token selection mode when visiting descendant tokens.
    pub(super) selection: TokenSelection,
    /// Stop kinds halting descent into matching subtrees.
    pub(super) stops: &'a [KindBits],
    /// Grammar-derived mask of node kinds whose subtrees cannot contain matches.
    pub(super) skip_mask: KindMask,
    /// Lower bound on descendant `span.end` byte offset.
    pub(super) min_end_req: u32,
    /// Upper bound on descendant `span.start` byte offset.
    pub(super) max_start_allowed: u32,
}

/// Hashed sibling key for O(1) bucket lookup (zero wildcard fallback).
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum HashedKey {
    /// Single concrete 64-bit key hash.
    One(KeyHash),
    /// Two concrete 64-bit key hashes (inferred float matching both binary64 and binary32 buckets).
    Two(KeyHash, KeyHash),
}

/// Outcome of probing a keyed sibling property on a bound slot.
pub(super) enum MatchKeyProbe<T> {
    /// Property is undefined (or NaN) on this slot.
    Absent,
    /// Property yielded a defined key payload.
    Present(T),
}

/// Value read from a candidate or bound slot during a pushed join comparison.
pub(super) enum JoinVal<'a> {
    /// Signed integer value.
    Num(KeyNum),
    /// Borrowed source or static byte slice.
    Bytes(SourceBytes<'a>),
    /// Owned compact UTF-8 text value.
    Compact(CompactString),
    /// Canonical float ordering key paired with precision metadata.
    Float {
        /// Sortable canonical float key string.
        key: FloatKeyText,
        /// Precision classification for single/double/inferred floats.
        precision: FloatPrecision,
    },
    /// Structural expression comparison key.
    Expr(ExpressionKey),
}

/// Outcome of reading a join comparison value.
pub(super) enum JoinValFound<'a> {
    /// Requested property is undefined on this candidate or slot.
    Absent,
    /// Property yielded a comparable join value.
    Found(JoinVal<'a>),
}
