//! Passive inputs, zero-cost newtypes, and reusable per-worker scratch state for `walk_pass`.

use crate::direct_match::concepts::decision_dag::interface::DagResumeHit;
use crate::direct_match::concepts::matched_hits::schema::HitHeader;
use crate::direct_match::concepts::matcher::types::AncKindCount;
use crate::direct_match::concepts::program_ir::schema::SlotAncCount;
use crate::direct_match::concepts::screener::types::{ScreenerScratch, TokenRootPlan};
use crate::direct_match::concepts::token_roots::interface::{TokenRootHitList, TokenRootsScratch};
use crate::direct_match::concepts::vm_ir::schema::{
    AxisExec, BitWord, ClauseId, LexicalNoNode, SlotTarget, SourceBytes,
};
use crate::direct_match::schema::{BoundSlot, DirectProgram, WalkObserver};
use crate::direct_walk::schema::AncestorFrame;
use ryo_language::walk::concepts::syntax_tree::schema::{
    KindMask, NodeFacts, NodeList, SyntaxToken, SyntaxTokenList, TokenSelection,
};
use ryo_language::{ByteSpan, Count, Flag, KindBits, SyntaxProperty};
use std::collections::BTreeMap;

/// Private element alias matching `LiveChunkList::Precomputed(&[usize])`.
type LiveChunkSlot = usize;
/// Private element alias matching `FxHashSet::contains(&[u8])`.
type TupleByte = u8;

/// Single ASCII/leading source byte (`0xFF` sentinel when empty or non-ASCII).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(transparent)]
pub(super) struct WalkPassAsciiByte(pub(super) u8);

/// Transparent two-word 128-bit ASCII byte bitmask.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(transparent)]
pub(super) struct WalkAsciiMask(pub(super) [u64; 2]);

/// Byte-content summary for prefiltering fused regex chunks on one candidate line/token.
#[derive(Clone, Copy, Debug)]
pub(super) struct LineByteProfile {
    /// Raised when the slice contains at least one ASCII non-whitespace byte.
    pub(super) has_ascii_non_ws: Flag,
    /// Raised when the slice contains at least one ASCII decimal digit.
    pub(super) has_digit: Flag,
}

/// Ephemeral two-field collector appending matching fused-bucket clause IDs for one slice.
pub(super) struct BucketCollector<'a> {
    /// Borrowed candidate line or token bytes.
    pub(super) bytes: SourceBytes<'a>,
    /// Output clause accumulator.
    pub(super) out: &'a mut Vec<ClauseId>,
}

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

/// Which line fused bucket (`current`, `prev`, or `next`) is being dispatched.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum LineBucketSlot {
    /// Current line bucket (`program.body.line_dispatch`).
    Current,
    /// Previous-line lookback bucket (`program.body.line_prev_dispatch`).
    Prev,
    /// Next-line lookahead bucket (`program.body.line_next_dispatch`).
    Next,
}

/// Zero-based line ordinal into `line_tokens`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(transparent)]
pub(super) struct WalkLineIndex(pub(super) usize);

/// Lexical VM instruction pointer into `CompiledClause::vm.ops`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(transparent)]
pub(super) struct VmPc(pub(super) usize);

/// Lexical VM register index (`0..256`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(transparent)]
pub(super) struct RegId(pub(super) u8);

/// Saved length/index mark into a lexical VM stack buffer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(transparent)]
pub(super) struct LexStackMark(pub(super) usize);

/// Witness/match counter inside lexical descendant seals.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(transparent)]
pub(super) struct MatchCount(pub(super) u32);

/// Signed line number or line delta used by `JoinAffix::Add`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(transparent)]
pub(super) struct LineDelta(pub(super) i64);

/// Index into `CompiledClause::vm.ops` identifying a `CheckFact` / `DescendantAxis` instruction.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(transparent)]
pub(super) struct OpIndex(pub(super) usize);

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
    pub(super) clause_start: LexStackMark,
    /// Exclusive end index into `DirectProgramBody::binding_root_clauses`.
    pub(super) clause_end: LexStackMark,
    /// Start index into `WalkPassState::binding_nodes`.
    pub(super) node_start: LexStackMark,
    /// Exclusive end index into `WalkPassState::binding_nodes`.
    pub(super) node_end: LexStackMark,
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

/// Lightweight candidate held inside one lexical VM register (zero AST node handle).
#[derive(Clone, Copy, Debug)]
pub(super) enum LexCand {
    /// Whole-file virtual span (used for file-root clauses).
    File {
        /// Full byte span of the file.
        span: ByteSpan,
    },
    /// Concrete lexical token (or synthetic line token).
    Token {
        /// Lexical token metadata and byte span.
        token: SyntaxToken,
        /// Zero-based positional ordinal (token or line index).
        fi: Count,
    },
}

/// Register slot state inside the lexical VM.
#[derive(Clone, Copy, Debug)]
pub(super) enum LexReg {
    /// Unassigned register.
    Empty,
    /// Assigned lexical candidate.
    Full(LexCand),
}

/// Direct-indexed slot binding presence for O(1) tuple-set lookup.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum LexSlotPos {
    /// Capture slot has not been bound on the current branch.
    Unbound,
    /// Capture slot is bound at the given index inside `LexVmScratch::bindings`.
    Bound(LexStackMark),
}

/// Outcome of executing one non-branching lexical VM instruction.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum LexStepVerdict {
    /// Advance to `pc + 1`.
    Next,
    /// Predicate failed; unwind bindings and continue enclosing search.
    Reject,
}

/// Whether a yielded lexical fact query targets a single `CheckFact` or one arm of `CheckFactOr`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum LexFactKind {
    /// Single `VmOp::CheckFact` instruction.
    Single,
    /// Element `idx` inside `VmOp::CheckFactOr::tests`.
    AnyOf(LexStackMark),
}

/// Execution phase for a stream-mode (`StreamExists`/`StreamFirst`) lexical descendant frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum LexStreamPhase {
    /// Running the sub-program on the next candidate token.
    RunSub,
    /// Replaying collected sub-hits through the continuation PC.
    ReplayHits,
}

/// Execution phase for a collect-mode (`CollectLast`/`CollectCount`/`CollectMoreThan`) frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum LexCollectPhase {
    /// Collecting sub-program witnesses across all candidate tokens.
    CollectSubs,
    /// Replaying surviving witnesses through the continuation PC.
    ReplayWitnesses,
}

/// Explicit iterative continuation frame for the non-recursive lexical VM.
#[derive(Clone, Copy, Debug)]
pub(super) enum LexFrame {
    /// Resume executing `CapturePattern::Group` matches from pre-collected group spans.
    CaptureGroup {
        /// Instruction PC after `CapturePattern`.
        next_pc: VmPc,
        /// Saved binding stack length before entering this frame.
        saved_bindings: LexStackMark,
        /// Syntax kind of the matched candidate.
        cand_kind: KindBits,
        /// Positional field index of the matched candidate.
        cand_fi: Count,
        /// Optional capture slot target.
        slot: SlotTarget,
        /// Start index in `LexVmScratch::group_spans`.
        spans_start: LexStackMark,
        /// Exclusive end index in `LexVmScratch::group_spans`.
        spans_end: LexStackMark,
        /// Next group span index to dispatch.
        cursor: LexStackMark,
    },
    /// Probe mode (`ProbeExists`/`ProbeAbsent`/`ProbeCount`/`ProbeMoreThan`) descendant frame.
    DescProbe {
        /// Start PC of the sub-program body.
        sub_pc: VmPc,
        /// Continuation PC following the descendant axis.
        cont_pc: VmPc,
        /// Destination register receiving each candidate token.
        dst: RegId,
        /// Probe seal mode.
        exec: AxisExec,
        /// Saved binding stack length before entering this frame.
        saved_bindings: LexStackMark,
        /// Start index in `LexVmScratch::frame_toks`.
        toks_start: LexStackMark,
        /// Exclusive end index in `LexVmScratch::frame_toks`.
        toks_end: LexStackMark,
        /// Next token index to probe.
        cursor: LexStackMark,
        /// Number of tokens whose sub-program reached `EndSub`.
        matched_count: MatchCount,
        /// Raised if the currently running sub-program reached `EndSub`.
        saw_sub_hit: Flag,
        /// Raised when currently executing `cont_pc` (as opposed to `sub_pc`).
        in_cont: Flag,
    },
    /// Stream mode (`StreamExists`/`StreamFirst`) descendant frame.
    DescStream {
        /// Start PC of the sub-program body.
        sub_pc: VmPc,
        /// Continuation PC following the descendant axis.
        cont_pc: VmPc,
        /// Destination register receiving each candidate token.
        dst: RegId,
        /// Raised for `AxisExec::StreamFirst`.
        first_only: Flag,
        /// Saved binding stack length before entering this frame.
        saved_bindings: LexStackMark,
        /// Start index in `LexVmScratch::frame_toks`.
        toks_start: LexStackMark,
        /// Exclusive end index in `LexVmScratch::frame_toks`.
        toks_end: LexStackMark,
        /// Next token index to evaluate.
        tok_cursor: LexStackMark,
        /// Start range index in `LexVmScratch::sub_hit_ranges` for this frame.
        hit_start: LexStackMark,
        /// Start binding index in `LexVmScratch::sub_hit_bindings` for this frame.
        bind_start: LexStackMark,
        /// Next range index in `LexVmScratch::sub_hit_ranges` to replay.
        hit_cursor: LexStackMark,
        /// Current stream execution phase.
        phase: LexStreamPhase,
    },
    /// Collector mode (`CollectLast`/`CollectCount`/`CollectMoreThan`) descendant frame.
    DescCollect {
        /// Start PC of the sub-program body.
        sub_pc: VmPc,
        /// Continuation PC following the descendant axis.
        cont_pc: VmPc,
        /// Destination register receiving each candidate token.
        dst: RegId,
        /// Collector seal mode.
        exec: AxisExec,
        /// Saved binding stack length before entering this frame.
        saved_bindings: LexStackMark,
        /// Start index in `LexVmScratch::frame_toks`.
        toks_start: LexStackMark,
        /// Exclusive end index in `LexVmScratch::frame_toks`.
        toks_end: LexStackMark,
        /// Next token index to evaluate.
        tok_cursor: LexStackMark,
        /// Start range index in `LexVmScratch::sub_hit_ranges` for collected witnesses.
        witness_start: LexStackMark,
        /// Start binding index in `LexVmScratch::sub_hit_bindings` for collected witnesses.
        bind_start: LexStackMark,
        /// Exclusive end range index in `LexVmScratch::sub_hit_ranges` for collected witnesses.
        witness_end: LexStackMark,
        /// Next witness range index to replay.
        witness_cursor: LexStackMark,
        /// Current collect execution phase.
        phase: LexCollectPhase,
    },
}

/// Request yielded by the iterative lexical VM whenever an instruction needs `LexicalFileServicePort`.
#[derive(Clone, Copy, Debug)]
pub(super) enum LexYield {
    /// Active clause execution completed.
    Done,
    /// Query `lexical.token_fact(token, property)` for `VmOp::CheckFact` or one arm of `CheckFactOr`.
    CheckFact {
        /// Instruction PC of `CheckFact` / `CheckFactOr`.
        op_pc: OpIndex,
        /// Whether this query is `Single` or `AnyOf(test_idx)`.
        kind: LexFactKind,
        /// Target lexical token.
        token: SyntaxToken,
        /// Syntax property to query.
        property: SyntaxProperty,
    },
    /// Query `lexical.file_tokens(selection, out)` for `VmOp::DescendantAxis(Token)` at `op_pc`.
    DescTokens {
        /// Instruction PC of `VmOp::DescendantAxis`.
        op_pc: OpIndex,
        /// Token selection filter.
        selection: TokenSelection,
        /// Enclosing parent span.
        parent_span: ByteSpan,
    },
}

/// Pending syntax-independent lexical clause candidate queued for iterative VM execution.
#[derive(Clone, Copy, Debug)]
pub(super) struct LexPendingItem {
    /// Admitted clause identifier.
    pub(super) cid: ClauseId,
    /// Root lexical candidate (file or token/line).
    pub(super) cand: LexCand,
}

/// Execution state of the iterative non-recursive lexical VM.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum LexExecState {
    /// No clause is currently executing.
    Idle,
    /// Execute instruction at `LexVmScratch::pc`.
    Step,
    /// Advance or unwind the top continuation frame in `LexVmScratch::frames`.
    Backtrack,
}

/// Active lexical pass stage drained sequentially by `WalkPassLexicalReader`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum LexStage {
    /// Draining flat token-root hits.
    FlatTokens,
    /// Draining direct token-root clauses over file tokens.
    DirectTokens,
    /// Draining file-root clauses.
    FileClauses,
    /// Draining line-root clauses one line at a time.
    LineClauses,
    /// All lexical stages finished.
    Done,
}

/// Reusable warm buffers for the iterative non-recursive lexical VM (zero per-clause heap churn).
#[derive(Debug)]
pub(super) struct LexVmScratch {
    /// Active instruction pointer.
    pub(super) pc: VmPc,
    /// Active clause identifier.
    pub(super) active_cid: ClauseId,
    /// Current iterative execution state (`Idle`, `Step`, or `Backtrack`).
    pub(super) exec_state: LexExecState,
    /// Active arm index inside `VmOp::CheckFactOr::tests`.
    pub(super) fact_or_idx: LexStackMark,
    /// Register file for the active clause.
    pub(super) regs: Vec<LexReg>,
    /// Active capture bindings stack.
    pub(super) bindings: Vec<BoundSlot<LexicalNoNode>>,
    /// Reusable tuple-set encoding scratch buffer.
    pub(super) tuple_buf: Vec<TupleByte>,
    /// Explicit iterative continuation stack.
    pub(super) frames: Vec<LexFrame>,
    /// Flat arena of candidate tokens pushed by active `Desc*` frames.
    pub(super) frame_toks: Vec<SyntaxToken>,
    /// Flat arena of matched capture group spans pushed by active `CaptureGroup` frames.
    pub(super) group_spans: Vec<ByteSpan>,
    /// Flat range index for collected descendant sub-hits into `sub_hit_bindings`.
    pub(super) sub_hit_ranges: Vec<SpanRange>,
    /// Flat binding arena for collected descendant sub-hits across active frames.
    pub(super) sub_hit_bindings: Vec<BoundSlot<LexicalNoNode>>,
    /// Direct-indexed O(1) slot -> latest binding index lookup table for tuple-set evaluation.
    pub(super) slot_pos: Vec<LexSlotPos>,
    /// Prebuilt O(1) kind-mask entries for lexical direct token-root clauses.
    pub(super) direct_entries: Vec<DirectTokenEntry>,
    /// Warm buffer for direct file tokens in lexical passes.
    pub(super) direct_toks: SyntaxTokenList,
    /// Small FIFO batch of pending clause candidates drained by the flat lexical/line loop.
    pub(super) pending: Vec<LexPendingItem>,
    /// Next FIFO index into `pending`.
    pub(super) pending_cursor: LexStackMark,
    /// Active lexical pass stage.
    pub(super) stage: LexStage,
    /// Cursor into `token_hits` during `LexStage::FlatTokens`.
    pub(super) flat_idx: LexStackMark,
    /// Token cursor into `direct_toks` during `LexStage::DirectTokens`.
    pub(super) tok_idx: LexStackMark,
    /// Entry cursor into `direct_entries` during `LexStage::DirectTokens`.
    pub(super) ent_idx: LexStackMark,
    /// Cursor into `file_clauses` during `LexStage::FileClauses`.
    pub(super) file_idx: LexStackMark,
    /// Cursor into `line_tokens` during `LexStage::LineClauses`.
    pub(super) line_idx: LexStackMark,
    /// Raised when at least one non-spatial syntax-independent line clause is active.
    pub(super) has_lines: Flag,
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
    /// Depth at which token-root subtree pruning became active (0 if unpruned).
    pub(super) token_pruned_depth: Count,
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
pub struct WalkPassInput<'a, 'p> {
    /// Compiled pack program.
    pub program: &'a DirectProgram,
    /// Raw UTF-8 source bytes.
    pub source: SourceBytes<'a>,
    /// Execution observer (`Quiet` or `Profiled`).
    pub observer: &'p mut WalkObserver<'a>,
}

/// Bundled session construction inputs for `WalkPassServicePort::Session`.
#[derive(Debug)]
pub struct WalkPassSessionBind<'a, 'p, Owner, T, MS, TDS, F> {
    /// Immutable borrow of the stateless walk-pass service.
    pub owner: &'p Owner,
    /// Mutable borrow of per-worker reusable pass scratch buffers.
    pub scratch: &'p mut WalkPassScratch,
    /// Borrow of the live native syntax tree.
    pub tree: &'p T,
    /// Active structural matcher session for `tree`.
    pub matcher: &'p mut MS,
    /// Active trie dispatch session for `tree`.
    pub decision_dag: &'p mut TDS,
    /// Per-pass program, source, and observer inputs.
    pub input: WalkPassInput<'a, 'p>,
    /// Streaming chunk callback invoked whenever accumulated hits reach `HIT_SLAB_FLUSH_THRESHOLD`.
    pub on_chunk: F,
}

/// Reusable precomputed live regex chunk index buffers for current, previous, and next line buckets.
#[derive(Debug)]
pub(super) struct LineLiveChunks {
    /// Reusable live regex chunk indices for `line_dispatch`.
    pub(super) cur: Vec<LiveChunkSlot>,
    /// Reusable live regex chunk indices for `line_prev_dispatch`.
    pub(super) prev: Vec<LiveChunkSlot>,
    /// Reusable live regex chunk indices for `line_next_dispatch`.
    pub(super) next: Vec<LiveChunkSlot>,
}

/// Reusable per-worker scratch buffers owned outside stateless [`super::interface::WalkPassServicePort`].
#[derive(Debug)]
pub struct WalkPassScratch {
    /// Reusable screener worker scratch.
    pub(super) screener: ScreenerScratch,
    /// Reusable token-roots worker scratch.
    pub(super) token_roots: TokenRootsScratch,
    /// Reusable per-file line-start byte offset cache.
    pub(super) line_starts: Vec<Count>,
    /// Reusable candidate clause buffer populated by trie dispatch.
    pub(super) candidates: Vec<ClauseId>,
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
    pub(super) token_hits: TokenRootHitList,
    /// Reusable spatial containment CSR cache avoiding per-file spatial allocation churn.
    pub(super) spatial_cache: SpatialSetCache,
    /// Reusable lexical token buffer for `LexicalWalk` descendant token axes.
    pub(super) lexical_tokens: SyntaxTokenList,
    /// Reusable warm lexical VM buffers persisted across files on this worker.
    pub(super) lex_vm: LexVmScratch,
    /// Reusable hit headers for rejected-file lexical passes persisted across files.
    pub(super) lexical_headers: Vec<HitHeader>,
    /// Reusable hit bindings for rejected-file lexical passes persisted across files.
    pub(super) lexical_bindings: Vec<BoundSlot<LexicalNoNode>>,
    /// Reusable hit ancestor counts for rejected-file lexical passes persisted across files.
    pub(super) lexical_anc_counts: Vec<SlotAncCount>,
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
    /// Raised when token-root pruning activated at this node.
    pub(super) pruned_here: Flag,
}
