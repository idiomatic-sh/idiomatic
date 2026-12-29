//! Passive data types and reusable per-file scratch buffers for the flat register VM matcher.

mod desc_cache;
mod sib_cache;
mod slots_buf;
mod worker_scratch;

pub(super) use self::desc_cache::{
    BuildBucketLink, BuildMultiHead, BuildOpenFrame, CachedAncNode, CachedDescNode, CandMatSpec,
    DescBucketRef, DescDfsStep, DescKeyCache, DescKeyIndex, EdgeShardList, FirstShardEntry,
    NO_ANC_PARENT, NO_MST_OFFSET, NO_OWNER_IDX, NO_STOP_REGION, OwnerInterval, OwnerKey,
    PendingNestedCand, RecycledDescSlot, RecycledEdgeList, ShardEntry, SnapEnd, StopNodeEntry,
    StopNodeId, StopPathCache, StopScopeKey,
};
pub(super) use self::sib_cache::{
    PrefixCandidate, PrefixIndex, PrefixScan, PrefixStack, SibBuildHead, SibBuildLink,
    SiblingBucket, SiblingIndexTag, SiblingKeyCache, SiblingKeyIndex, SlotOrder, SlotSelect,
};
pub(super) use self::slots_buf::BoundSlotsBuf;
pub(super) use self::worker_scratch::MatcherWorkerScratch;
use super::constants::DIRECT_ITEMS_SLOTS;
use crate::direct_match::concepts::vm_ir::ops::{DirectItemsGranularity, VmProgram};
use crate::direct_match::concepts::vm_ir::schema::{
    AncScope, AxisExec, CompiledFactTest, EdgeId, KindFilter, KindSpec,
};
use crate::direct_match::schema::hit_slab::HitSlab;
use crate::direct_match::schema::internal::{AncCountQuery, MAX_VM_REGS, SlotAncCount};
use crate::direct_match::schema::{BoundSlot, ClauseId, NodeIdentity, SourceBytes};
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

/// Reusable lifetime-free per-worker matcher scratch owned outside stateless [`MatcherServicePort`].
pub struct MatcherScratch(pub(super) MatcherWorkerScratch);

impl std::fmt::Debug for MatcherScratch {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("MatcherScratch").finish_non_exhaustive()
    }
}

impl MatcherScratch {
    /// Allocate fresh empty reusable matcher scratch buffers.
    #[must_use]
    pub fn empty() -> Self {
        Self(MatcherWorkerScratch::new())
    }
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
    /// O(1) incremental per-`KindBits` counts mirroring `base_ancestors` (empty iff `base_ancestors` is empty).
    pub base_anc_counts: &'a [u32],
    /// Extra ancestors pushed while descending.
    pub extra_ancestors: &'a mut Vec<AncestorFrame<Node>>,
    /// Source line tokens populated during `line` root evaluation (`prev`/`next` line axes).
    pub line_tokens: &'a [SyntaxToken],
}

/// Co-mutated traversal step and structural-hit sink passed into one matcher invocation.
#[derive(Debug)]
pub struct MatchTarget<'a, 's, Node> {
    /// Per-node borrowed traversal context slices.
    pub step: &'a mut NodeStep<'s, Node>,
    /// Output flat slab collecting surviving structural hits.
    pub hits: &'a mut HitSlab<Node>,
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
pub(crate) struct KeyNum(
    /// Signed 64-bit integer scalar value.
    pub(crate) i64,
);

/// Transparent owned float canonical key text for pushed join comparisons.
#[repr(transparent)]
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct FloatKeyText(
    /// Canonical sortable floating-point key string.
    pub(super) String,
);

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

/// Work remaining after the child kind has matched.
pub(super) enum ChildMatch<'a> {
    /// The node is needed by a binding, nested navigation, or capture.
    Bind,
    /// Kind alone proves the child predicate.
    Kind,
    /// The entire predicate consumes one borrowed fact from this child.
    Fact(&'a CompiledFactTest),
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

/// Worklist item for iterative `through` wrapper unwrapping (zero per-call heap allocation).
#[derive(Clone, Copy)]
pub(super) enum ThroughWorkItem<Node> {
    /// Push a wrapper node's ancestor frame right before visiting its children.
    EnterAnc(AncestorFrame<Node>),
    /// Visit one candidate node and enqueue matching `through` wrapper children.
    Visit {
        /// AST node handle.
        node: Node,
        /// Cached node facts.
        facts: NodeFacts,
    },
    /// Pop the ancestor frame pushed when entering a `through` wrapper node.
    LeaveAnc,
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
        /// Field ordinal, or `UNRESOLVED_FI` in the significant token view.
        fi: Count,
        /// Token rank in the direct list or, until resolved, the significant list.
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
        /// Stop-region identifier for `KeyCacheTarget::Descendant` (`NO_STOP_REGION` otherwise).
        stop_region: u32,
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
        /// End of the latest non-trivia item, as a direct-list index.
        significant_end: Count,
    },
}

/// Full-list address of a significant lexical token.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct TokenLocation {
    /// Offset among children and tokens in source order.
    pub(super) position: Count,
    /// Offset among all direct lexical tokens.
    pub(super) ordinal: Count,
}

/// Half-open interval in the file's contiguous token locations.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct SignificantOrdinalRange {
    /// First projected token for this owner.
    pub(super) start: Count,
    /// First token beyond this owner.
    pub(super) end: Count,
}

/// File-local dense correspondence between direct token views.
pub(super) struct TokenRanks<Node> {
    /// One range per referenced owner, independent of the path reaching it.
    pub(super) owners: FxHashMap<Node, SignificantOrdinalRange>,
    /// Contiguous addresses by significant ordinal, shared across all owners.
    pub(super) locations: Vec<TokenLocation>,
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

/// Active `CollectKeys` index-building slot watermark (skipping outer-slot joins/filters).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum CollectKeysBase {
    /// Normal VM execution (evaluate every join and axis).
    Inactive,
    /// Cacheable `CollectKeys` build whose inner slots start at `Count`.
    Active(Count),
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
    /// bounded cache of keyed sibling hash indices.
    pub(super) sibling_index: SiblingKeyCache<Node>,
    /// bounded cache of keyed descendant hash indices.
    pub(super) desc_index: DescKeyCache<Node>,
    /// Reusable scratch buffer for child/field AST node lists.
    pub(super) nodes_buf: Vec<Node>,
    /// Reusable scratch buffer for lexical token lists.
    pub(super) toks_buf: Vec<SyntaxToken>,
    /// Reusable scratch buffer for sibling direct-item slices.
    pub(super) sib_scratch: Vec<CachedDirectItem<Node>>,
    /// Reusable per-field child ordinal counter used while populating direct-items slots.
    pub(super) field_counts: FxHashMap<FieldCode, usize>,
    /// bounded cache of direct child/token lists.
    pub(super) direct_items: DirectItemsCache<Node>,
    /// Flat inline register file holding active VM candidates (zero heap allocation).
    pub(super) regs: [RegSlot<Node>; MAX_VM_REGS],
    /// Stack of bound capture slots for the active derivation path (inline for <= 8 slots).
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
    /// Flat per-root pool of precomputed `SlotAncCount` values referenced by `AncKindsRef` (O(1) per capture).
    pub(super) anc_pool: Vec<SlotAncCount>,
    /// Peak `anc_pool.len()` observed during this session (for O(D) linear storage verification).
    pub(super) anc_pool_peak: usize,
    /// Live O(1) incremental ancestor counts for each `AncCountQuery` of the active clause.
    pub(super) anc_query_counts: Vec<u32>,
    /// Stack of saved `anc_query_counts` snapshots across axis continuations and DFS walks.
    pub(super) anc_query_save: Vec<u32>,
    /// Total per-kind counter reads performed during `run_vm` ancestor initialization (O(1) per root).
    pub(super) anc_init_steps: u64,
    /// Memoization table for ancestor probe outcomes keyed by `(edge_id, node_identity)`, referencing `memo_nodes`.
    pub(super) anc_probe_memo: FxHashMap<(EdgeId, NodeIdentity), (u32, Flag)>,
    /// Memoization table for enclosing ancestor/nearest chain outcomes keyed by `(edge_id, node_identity)`.
    pub(super) anc_chain_memo: FxHashMap<(EdgeId, NodeIdentity), (u32, Flag)>,
    /// Flat per-file node table verifying exact `Node` equality for recycled lifetime-free memo maps.
    pub(super) memo_nodes: Vec<Node>,
    /// Reusable bounded scratch stack recording visited frames during one ancestor-chain walk.
    pub(super) anc_chain_scratch: Vec<(NodeIdentity, Node)>,
    /// Reusable bounded iterative DFS worklist stack for `descendant` traversal.
    pub(super) desc_stack: Vec<DescWorkItem<Node>>,
    /// Reusable bounded iterative worklist stack for `through` wrapper unwrapping.
    pub(super) through_work: Vec<ThroughWorkItem<Node>>,
    /// Negative memoization table for semantic edge probes referencing `memo_nodes`.
    pub(super) sem_neg_memo: FxHashMap<(EdgeId, NodeIdentity), u32>,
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
    /// Sorted capture slots with an observable field ordinal.
    pub(super) indexed_slots: &'a [Count],
    /// Deduplicated `ancestor_count(slot, kinds)` specifications for this clause.
    pub(super) anc_count_queries: &'a [AncCountQuery],
    /// Output flat slab accumulating surviving structural hits.
    pub(super) hits: &'a mut HitSlab<Node>,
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
