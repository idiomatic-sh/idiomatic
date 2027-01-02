//! Passive inputs, zero-cost newtypes, and reusable per-worker scratch state for `walk_pass`.

use crate::direct_match::concepts::decision_dag::interface::DagResumeHit;
use crate::direct_match::concepts::matched_hits::schema::HitHeader;
use crate::direct_match::concepts::matcher::types::AncKindCount;
use crate::direct_match::concepts::program_ir::schema::SlotAncCount;
use crate::direct_match::concepts::screener::types::{ScreenScratch, TokenRootPlan};
use crate::direct_match::concepts::token_roots::interface::{
    ClauseIdList, RootScanHit, RootScanHitList, RootScanScratch,
};
use crate::direct_match::concepts::vm_ir::schema::{BitWord, ClauseId, LexicalNoNode, SourceBytes};
use crate::direct_match::schema::{BoundSlot, DirectProgram, WalkObserver};
use crate::direct_walk::schema::AncestorFrame;
use ryo_language::walk::concepts::syntax_tree::schema::{
    KindMask, NodeFacts, NodeList, SyntaxToken, SyntaxTokenList,
};
use ryo_language::{ByteSpan, Count, Flag, KindBits};
use std::collections::BTreeMap;

/// Single ASCII/leading source byte (`0xFF` sentinel when empty or non-ASCII).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(transparent)]
pub(super) struct WalkPassAsciiByte(pub(super) u8);

/// 64-bit bitmask of scoped ancestor guards (`0..64`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(transparent)]
pub(super) struct GuardMask(pub(super) u64);

/// Dense scoped ancestor guard ordinal (`0..64`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(transparent)]
pub(super) struct GuardId(pub(super) u8);

/// Active nesting depth counter for one scoped ancestor guard.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(transparent)]
pub(super) struct GuardDepth(pub(super) u32);

/// Base clause ordinal (`word_idx << 6`) for one 64-bit admission bitset word.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(transparent)]
pub(super) struct ClauseBitWordBase(pub(super) usize);

/// Unwind entry recording a walk depth and guard ordinal to decrement on `leave`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct GuardUndoEntry {
    /// Walk depth at which `guard_id` became active.
    pub(super) depth: Count,
    /// Activated guard ordinal (`0..64`).
    pub(super) guard_id: GuardId,
}

/// Precomputed live scoped-guard bitmask and trigger `KindMask` for one pass.
#[derive(Clone, Copy, Debug)]
pub(super) struct LiveGuards {
    /// Bitmask of scoped ancestor guards referenced by admitted clauses.
    pub(super) live_mask: GuardMask,
    /// Syntax kind mask of AST nodes that trigger at least one live guard.
    pub(super) trigger_mask: KindMask,
}

/// Inclusive start offset into `KindSpanCsr::spans`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(transparent)]
pub(super) struct SpanOffset(pub(super) usize);

/// Number of merged spans for one syntax kind in `KindSpanCsr::spans`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(transparent)]
pub(super) struct SpanLen(pub(super) usize);

/// Flat contiguous range `[start, start + len)` indexing into `KindSpanCsr::spans`.
#[derive(Clone, Copy, Debug)]
pub(super) struct SpanRange {
    /// Inclusive start offset into `KindSpanCsr::spans`.
    pub(super) start: SpanOffset,
    /// Number of merged spans for this kind.
    pub(super) len: SpanLen,
}

/// Index into `SpatialSetCache::merged_unions`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(transparent)]
pub(super) struct MergedUnionId(pub(super) usize);

/// Zero-based line ordinal into `line_tokens`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(transparent)]
pub(super) struct WalkLineIndex(pub(super) usize);

/// Saved length/index mark into a per-pass scratch buffer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(transparent)]
pub(super) struct SliceMark(pub(super) usize);

/// One AST node's kind and source byte span collected for line spatial filtering.
#[derive(Clone, Copy, Debug)]
pub(super) struct SpatialSpan {
    /// Syntax kind of the collected node.
    pub(super) kind: KindBits,
    /// Source byte span of the collected node.
    pub(super) span: ByteSpan,
}

/// Active AST-kind mask and enablement flag for line spatial filtering.
#[derive(Clone, Copy, Debug)]
pub(super) struct SpatialMask {
    /// Mask of syntax kinds whose spans must be collected during the preorder walk.
    pub(super) mask: KindMask,
    /// Raised when at least one active line clause applies a spatial filter.
    pub(super) active: Flag,
}

/// Flat CSR storage of per-kind sorted, non-overlapping AST byte spans (`O(S)` contiguous memory).
#[derive(Debug)]
pub(super) struct KindSpanCsr {
    /// Reusable sorting scratch avoiding per-file `Vec` allocation.
    pub(super) sorted_scratch: Vec<SpatialSpan>,
    /// Map from present `KindBits` to its contiguous slice range inside `spans`.
    pub(super) ranges: BTreeMap<KindBits, SpanRange>,
    /// Flat contiguous arena storing all merged per-kind spans back-to-back.
    pub(super) spans: Vec<ByteSpan>,
}

/// Closed lazy cache slot for one `SpatialSetId`'s active AST byte spans.
#[derive(Clone, Copy, Debug)]
pub(super) enum CachedSpatialSet {
    /// Active kind projection has not been requested by any candidate line yet.
    Unbuilt,
    /// None of the set's kinds appear in this file (zero allocation).
    Empty,
    /// Exactly one kind from the set is present in this file; borrow from `by_kind` zero-copy.
    SingleKind(KindBits),
    /// Two or more distinct kinds are present; index into deduplicated `merged_unions`.
    Merged(MergedUnionId),
}

/// Per-file spatial containment cache combining flat CSR per-kind spans with zero-copy
/// single-kind projections and canonical-subset-deduplicated k-way merged interval unions.
#[derive(Debug)]
pub(super) struct SpatialSetCache {
    /// Flat CSR per-kind sorted non-overlapping AST spans (`O(S)` contiguous storage).
    pub(super) by_kind: KindSpanCsr,
    /// Lazily resolved projections indexed by `SpatialSetId`.
    pub(super) sets: Vec<CachedSpatialSet>,
    /// Canonical sorted present-kind subset (`len >= 2`) -> index into `merged_unions`.
    pub(super) merged_index: BTreeMap<Box<[KindBits]>, MergedUnionId>,
    /// Deduplicated k-way merged interval unions for active subsets of `>= 2` kinds.
    pub(super) merged_unions: Vec<Vec<ByteSpan>>,
}

/// Borrowed per-clause admission bitset for bounded fused-chunk liveness checks.
#[derive(Clone, Copy, Debug)]
pub(super) struct AdmittedBitset<'a>(pub(super) &'a [BitWord]);

/// Whether a `leave` callback observed an ancestor-stack or depth invariant violation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum WalkBalanceState {
    /// All `enter`/`leave` callbacks and ancestor counters remained balanced.
    Balanced,
    /// An unbalanced `leave`, mismatched node, or counter underflow occurred.
    Corrupted,
}

/// Whether a visited node's span intersects any prechecked active token-root span.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum TokenSpanMatch {
    /// No active token-root span overlaps this node.
    None,
    /// At least one active token-root span falls within this node.
    Overlaps,
}

/// Whether `MatcherSession::begin_node` has already been invoked on the current node.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum PassNodeSession {
    /// `begin_node` has not yet been called for the current node.
    Idle,
    /// `begin_node` has already been called for the current node.
    Begun,
}

/// Lazily loaded facts and leading byte for one candidate binding node.
#[derive(Clone, Copy, Debug)]
pub(super) enum LazyNodeFacts {
    /// Node facts have not been queried yet (no clause matched this node's kind).
    Unloaded,
    /// Loaded node facts and optional first ASCII byte of the node slice.
    Loaded {
        /// Cached facts from `tree.node(node)`.
        facts: NodeFacts,
        /// First source byte (`0xFF` sentinel when empty or non-ASCII).
        first_byte: WalkPassAsciiByte,
    },
}

/// Lazily sliced source bytes covering one active node's span.
#[derive(Clone, Copy, Debug)]
pub(super) enum LazyBytes<'a> {
    /// Span has not yet been sliced out of `source`.
    Unloaded,
    /// Span has been validated and sliced.
    Loaded(SourceBytes<'a>),
}

/// Range of indexed binding-root clauses and their fetched nodes for one active `BindingNodeFilter`.
#[derive(Clone, Copy, Debug)]
pub(super) struct BindingGroupSpan {
    /// Start index into `DirectProgramBody::binding_root_clauses`.
    pub(super) clause_start: SliceMark,
    /// Exclusive end index into `DirectProgramBody::binding_root_clauses`.
    pub(super) clause_end: SliceMark,
    /// Start index into `WalkPassState::binding_nodes`.
    pub(super) node_start: SliceMark,
    /// Exclusive end index into `WalkPassState::binding_nodes`.
    pub(super) node_end: SliceMark,
}

/// Precomputed direct token-root filter entry avoiding linear kind scans per token.
#[derive(Clone, Copy, Debug)]
pub(super) struct DirectTokenEntry {
    /// Admitted clause identifier.
    pub(super) cid: ClauseId,
    /// Raised when `kind_mask` is unconstrained (accepts every token kind).
    pub(super) any_kind: Flag,
    /// O(1) bitset of allowed token kinds.
    pub(super) kind_mask: KindMask,
}

/// Precomputed per-pass flags and spatial mask produced before resetting `WalkPassState`.
#[derive(Debug, Clone, Copy)]
pub(super) struct PassSetup {
    /// Whether ancestor kind counts must be tracked during preorder walk.
    pub(super) track_anc_counts: Flag,
    /// Whether ancestor frames must be pushed during preorder walk.
    pub(super) needs_ancestors: Flag,
    /// Whether Phase-2 exclude span pruning is enabled for this pass.
    pub(super) exclude_span_pruned: Flag,
    /// Spatial kind mask and activity flag for line-clause collection.
    pub(super) spatial: SpatialMask,
    /// Whether a preorder AST walk is required for this pass.
    pub(super) need_preorder: Flag,
}

/// Passive per-pass mutable traversal state owned by `WalkPassReader`.
#[derive(Debug)]
pub(super) struct WalkPassState<Node> {
    /// Computed token-root scan plan for the active pass.
    pub(super) token_plan: TokenRootPlan,
    /// Raised when any active clause requires maintaining the ancestor stack.
    pub(super) needs_ancestors: Flag,
    /// Raised during Phase-2 exclude walks when subtree span pruning is active.
    pub(super) exclude_span_pruned: Flag,
    /// Active ancestor stack along the current preorder path.
    pub(super) ancestors: Vec<AncestorFrame<Node>>,
    /// Raised when `scratch.anc_kind_counts` is actively maintained on ancestor push/pop.
    pub(super) track_anc_counts: Flag,
    /// Scratch ancestor buffer used by matcher semantic-edge lookups.
    pub(super) extra_anc: Vec<AncestorFrame<Node>>,
    /// Reusable per-node buffer of prefix-proven DAG resume handoffs.
    pub(super) dag_resumes: Vec<DagResumeHit<Node>>,
    /// Scratch node buffer populated by `tree.binding_nodes` during indexed binding-root dispatch.
    pub(super) binding_nodes: NodeList<Node>,
    /// Active binding-root groups collected for the current pass.
    pub(super) binding_groups: Vec<BindingGroupSpan>,
    /// Current preorder nesting depth.
    pub(super) walk_depth: Count,
    /// Kind mask of AST nodes whose spans are recorded for line spatial filtering.
    pub(super) active_spatial_mask: KindMask,
    /// Raised when any active line clause uses a spatial filter.
    pub(super) has_spatial: Flag,
    /// Latched release-mode balance state propagated to `WalkError::Library` on corruption.
    pub(super) balance: WalkBalanceState,
    /// Bitmask of scoped ancestor guards used by admitted clauses in the current pass.
    pub(super) live_guards_mask: GuardMask,
    /// Kind mask of AST nodes that trigger at least one live scoped ancestor guard.
    pub(super) guard_trigger_mask: KindMask,
    /// Bitmask of scoped ancestor guards currently active on the walk ancestor stack.
    pub(super) active_guards: GuardMask,
    /// Active nesting depth counter per scoped ancestor guard (`0..64`).
    pub(super) guard_depths: [GuardDepth; 64],
    /// Unwind stack recording `(walk_depth, guard_id)` entries to decrement on `leave`.
    pub(super) guard_undo: Vec<GuardUndoEntry>,
    /// Active structural hit headers accumulated for the current pass.
    pub(super) pass_headers: Vec<HitHeader>,
    /// Active structural hit bindings accumulated for the current pass.
    pub(super) pass_bindings: Vec<BoundSlot<Node>>,
    /// Active structural hit ancestor counts accumulated for the current pass.
    pub(super) pass_anc_counts: Vec<SlotAncCount>,
    /// Reusable scratch hit headers for evaluating scoped ancestor guard VMs.
    pub(super) guard_headers: Vec<HitHeader>,
    /// Reusable scratch hit bindings for evaluating scoped ancestor guard VMs.
    pub(super) guard_bindings: Vec<BoundSlot<Node>>,
    /// Reusable scratch hit ancestor counts for evaluating scoped ancestor guard VMs.
    pub(super) guard_anc_counts: Vec<SlotAncCount>,
}

/// Per-pass borrowed inputs for one preorder or lexical pass over a file.
#[derive(Debug)]
pub struct PassInput<'a, 'p> {
    /// Compiled pack program.
    pub program: &'a DirectProgram,
    /// Raw UTF-8 source bytes.
    pub source: SourceBytes<'a>,
    /// Execution observer (`Quiet` or `Profiled`).
    pub observer: &'p mut WalkObserver<'a>,
}

/// Bundled session construction inputs for `WalkPassServicePort::Session`.
#[derive(Debug)]
pub struct PassSessionBind<'a, 'p, Owner, T, MS, TDS, F> {
    /// Immutable borrow of the stateless walk-pass service.
    pub owner: &'p Owner,
    /// Mutable borrow of per-worker reusable pass scratch buffers.
    pub scratch: &'p mut PassScratch,
    /// Borrow of the live native syntax tree.
    pub tree: &'p T,
    /// Active structural matcher session for `tree`.
    pub matcher: &'p mut MS,
    /// Active trie dispatch session for `tree`.
    pub decision_dag: &'p mut TDS,
    /// Per-pass program, source, and observer inputs.
    pub input: PassInput<'a, 'p>,
    /// Streaming chunk callback invoked whenever accumulated hits reach `HIT_SLAB_FLUSH_THRESHOLD`.
    pub on_chunk: F,
}

/// Bundled session construction inputs for `WalkPassServicePort::LexicalWalk`.
#[derive(Debug)]
pub struct LexicalWalkBind<'a, 'p, Owner, L, MS, F> {
    /// Immutable borrow of the stateless walk-pass service.
    pub owner: &'p Owner,
    /// Mutable borrow of per-worker reusable pass scratch buffers.
    pub scratch: &'p mut PassScratch,
    /// Borrow of the rejected file's `LexicalFileServicePort`.
    pub lexical: &'p L,
    /// Active structural matcher session bound to `lexical`.
    pub matcher: &'p mut MS,
    /// Per-pass program, source, and observer inputs.
    pub input: PassInput<'a, 'p>,
    /// Streaming chunk callback invoked on bounded lexical hit chunks and final remainder.
    pub on_chunk: F,
}

/// Reusable precomputed live regex chunk index buffers for current, previous, and next line buckets.
#[derive(Debug)]
pub(super) struct LineLiveChunks {
    /// Reusable live regex chunk indices for `line_dispatch`.
    pub(super) cur: Vec<Count>,
    /// Reusable live regex chunk indices for `line_prev_dispatch`.
    pub(super) prev: Vec<Count>,
    /// Reusable live regex chunk indices for `line_next_dispatch`.
    pub(super) next: Vec<Count>,
}

/// Reusable per-worker scratch buffers owned outside stateless [`super::interface::WalkPassServicePort`].
#[derive(Debug)]
pub struct PassScratch {
    /// Reusable screener worker scratch.
    pub(super) screener: ScreenScratch,
    /// Reusable token-roots worker scratch.
    pub(super) token_roots: RootScanScratch,
    /// Reusable per-file line-start byte offset cache.
    pub(super) line_starts: Vec<Count>,
    /// Reusable candidate clause buffer populated by trie or line-bucket dispatch.
    pub(super) candidates: ClauseIdList,
    /// Reusable active line-clause buffer populated once per pass.
    pub(super) active_lines: Vec<ClauseId>,
    /// Reusable incremental O(1) per-`KindBits` ancestor counts persisted across files.
    pub(super) anc_kind_counts: Vec<AncKindCount>,
    /// Reusable collected AST spans used for line spatial filtering across files.
    pub(super) spatial_spans: Vec<SpatialSpan>,
    /// Reusable per-file line tokens buffer avoiding per-file `Vec<SyntaxToken>` allocations.
    pub(super) line_tokens: Vec<SyntaxToken>,
    /// Reusable live regex chunk index buffers for line fused buckets.
    pub(super) line_live: LineLiveChunks,
    /// Reusable lifetime-free token-root hit buffer persisted across files on this worker.
    pub(super) token_hits: RootScanHitList,
    /// Reusable spatial containment CSR cache avoiding per-file spatial allocation churn.
    pub(super) spatial_cache: SpatialSetCache,
    /// Prebuilt O(1) kind-mask entries for lexical direct token-root clauses.
    pub(super) direct_entries: Vec<DirectTokenEntry>,
    /// Warm buffer for direct file tokens in rejected-file lexical passes.
    pub(super) direct_toks: SyntaxTokenList,
    /// Reusable batch of surviving line-root clause candidates for one line.
    pub(super) pending_lines: Vec<RootScanHit>,
    /// Next FIFO cursor into `pending_lines`.
    pub(super) pending_cursor: SliceMark,
    /// Reusable hit headers for rejected-file lexical passes persisted across files.
    pub(super) lexical_headers: Vec<HitHeader>,
    /// Reusable hit bindings for rejected-file lexical passes persisted across files.
    pub(super) lexical_bindings: Vec<BoundSlot<LexicalNoNode>>,
    /// Reusable hit ancestor counts for rejected-file lexical passes persisted across files.
    pub(super) lexical_anc_counts: Vec<SlotAncCount>,
    /// Reusable scratch ancestor buffer for lexical matcher invocations.
    pub(super) lexical_extra_anc: Vec<AncestorFrame<LexicalNoNode>>,
}

/// Outcome of pre-guard active node processing in `PreorderVisitorServicePort::enter`.
#[derive(Clone, Copy, Debug)]
pub(super) enum EnterStep {
    /// Prune the subtree immediately without descending into children.
    SkipSubtree,
    /// Continue into scoped guards and child descent with `EnterGuardStep`.
    Proceed(EnterGuardStep),
}

/// Intermediate state carried across scoped-guard evaluation during `PreorderVisitorServicePort::enter`.
#[derive(Clone, Copy, Debug)]
pub(super) struct EnterGuardStep {
    /// Dense kind ordinal of the entering node.
    pub(super) kidx: Count,
    /// Child walk depth to apply after guard evaluation.
    pub(super) next_depth: Count,
}
