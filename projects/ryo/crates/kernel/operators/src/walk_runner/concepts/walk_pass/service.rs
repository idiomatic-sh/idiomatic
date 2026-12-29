//! Stateless `WalkPassServicePort` implementation driving zero-copy preorder, binding-root, and lexical walks.

mod binding_root;
mod guards;
mod lexical;
pub(super) mod lines;
mod post_walk;
mod preorder;
pub(crate) mod stream;
mod visit;

use super::interface::{WalkPassServicePort, WalkPassSessionServicePort};
use super::types::{WalkPassInput, WalkPassScratch};
use crate::direct_match::concepts::decision_dag::interface::{
    DagResumeHit, DecisionDagSessionServicePort,
};
use crate::direct_match::concepts::matcher::interface::MatcherSessionServicePort;
use crate::direct_match::concepts::screener::constants::{KF_ACTIVE, KF_DESCEND};
use crate::direct_match::concepts::screener::interface::{
    ScreenerServicePort, ScreenerTableSessionServicePort as _,
};
use crate::direct_match::concepts::screener::types::{ExcludePlan, TokenRootPlan};
use crate::direct_match::concepts::token_roots::interface::TokenRootsServicePort;
use crate::direct_match::schema::hit_slab::HitSlab;
use crate::direct_match::schema::{
    ClauseId, DirectHit, DirectProgram, ExecutionObserver, FileContext, FileScreenFlags,
    KindFlagBits, LexicalNoNode, SourceBytes,
};
use crate::direct_walk::schema::AncestorFrame;
use crate::walk_runner::types::{ActiveDispatch, WalkPhase};
use instrumentation::{Instruments, PointName};
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_tree::interface::{
    LexicalFileServicePort, PreorderWalkServicePort as _, SyntaxTreeServicePort,
};
use ryo_language::walk::concepts::syntax_tree::schema::{KindMask, NodeFacts, TokenSelection};
use ryo_language::{ByteSpan, Count, Flag, KindBits};
use std::mem;

/// Test whether an ASCII byte is present in a 128-bit ASCII bitset.
#[inline]
pub(super) fn ascii_mask_contains(mask: &[u64; 2], byte: u8) -> Flag {
    if byte < 128 {
        let word_idx = usize::from(byte >> 6_u8);
        if let Some(&word) = mask.get(word_idx)
            && (word & (1_u64 << (byte & 63_u8))) != 0
        {
            return Flag::Raised;
        }
    }
    Flag::Lowered
}

/// Slice a byte span out of `src`, returning `WalkError::Library` if out of bounds.
#[inline]
pub(super) fn slice_span(
    src: SourceBytes<'_>,
    span: ByteSpan,
) -> Result<SourceBytes<'_>, WalkError> {
    let Ok(lo) = usize::try_from(span.start.0) else {
        return Err(WalkError::Library);
    };
    let Ok(hi) = usize::try_from(span.end.0) else {
        return Err(WalkError::Library);
    };
    src.0.get(lo..hi).map(SourceBytes).ok_or(WalkError::Library)
}

/// Maximum retained capacity for reusable line-start offsets across files.
pub(super) const LINE_STARTS_RETAIN_CAP: usize = 8_192;
/// Maximum retained capacity for the active preorder ancestor stack.
const ANCESTORS_RETAIN_CAP: usize = 64;
/// Maximum retained capacity for the incremental per-`KindBits` ancestor counter table.
const ANC_KIND_COUNTS_RETAIN_CAP: usize = 512;
/// Maximum retained capacity for collected spatial spans per pass.
const SPATIAL_SPANS_RETAIN_CAP: usize = 16_384;
/// Maximum retained capacity for active line-clause lists across files.
const ACTIVE_LINES_RETAIN_CAP: usize = 64;
/// Maximum retained capacity for reusable per-file line tokens across files.
const LINE_TOKENS_RETAIN_CAP: usize = 32_768;
/// Maximum retained capacity for reusable line-bucket live chunk indices across files.
const LINE_LIVE_CHUNKS_RETAIN_CAP: usize = 64;
/// Maximum retained capacity for reusable lifetime-free token-root hits across files (8K hits = 256 KB).
const TOKEN_HITS_RETAIN_CAP: usize = 8_192;
/// Maximum retained capacity for reusable lexical token buffers across files.
const LEXICAL_TOKENS_RETAIN_CAP: usize = 16_384;
/// Maximum retained capacity for reusable candidate-clause buffers across passes.
const CANDIDATES_RETAIN_CAP: usize = 64;
/// Maximum retained capacity for reusable DAG-resume buffers across passes.
const DAG_RESUMES_RETAIN_CAP: usize = 64;

/// Whether a `leave` callback observed an ancestor-stack or depth invariant violation.
#[derive(Clone, Copy, PartialEq, Eq)]
enum WalkBalanceState {
    /// All `enter`/`leave` callbacks and ancestor counters remained balanced.
    Balanced,
    /// An unbalanced `leave`, mismatched node, or counter underflow occurred.
    Corrupted,
}

/// Whether a visited node's span intersects any prechecked active token-root span.
#[derive(Clone, Copy, PartialEq, Eq)]
enum TokenSpanMatch {
    /// No active token-root span overlaps this node.
    None,
    /// At least one active token-root span falls within this node.
    Overlaps,
}

/// Map node kind flags and token-root overlap state to an `ActiveDispatch` mode.
#[inline]
const fn classify_dispatch(kf: KindFlagBits, tok_match: TokenSpanMatch) -> ActiveDispatch {
    match ((kf.0 & KF_ACTIVE) != 0, tok_match) {
        (true, TokenSpanMatch::Overlaps) => ActiveDispatch::Both,
        (true, TokenSpanMatch::None) => ActiveDispatch::NodeOnly,
        (false, TokenSpanMatch::Overlaps) => ActiveDispatch::TokenOnly,
        (false, TokenSpanMatch::None) => ActiveDispatch::ProfileOnly,
    }
}

/// Clear and capacity-cap reusable per-pass scratch buffers before starting a pass.
pub(super) fn reset_pass_scratch(scratch: &mut WalkPassScratch) {
    scratch.anc_kind_counts.clear();
    if scratch.anc_kind_counts.capacity() > ANC_KIND_COUNTS_RETAIN_CAP {
        scratch
            .anc_kind_counts
            .shrink_to(ANC_KIND_COUNTS_RETAIN_CAP);
    }
    scratch.spatial_spans.clear();
    if scratch.spatial_spans.capacity() > SPATIAL_SPANS_RETAIN_CAP {
        scratch.spatial_spans.shrink_to(SPATIAL_SPANS_RETAIN_CAP);
    }
    scratch.active_lines.clear();
    if scratch.active_lines.capacity() > ACTIVE_LINES_RETAIN_CAP {
        scratch.active_lines.shrink_to(ACTIVE_LINES_RETAIN_CAP);
    }
    scratch.line_tokens.clear();
    if scratch.line_tokens.capacity() > LINE_TOKENS_RETAIN_CAP {
        scratch.line_tokens.shrink_to(LINE_TOKENS_RETAIN_CAP);
    }
    scratch.line_live_cur.clear();
    if scratch.line_live_cur.capacity() > LINE_LIVE_CHUNKS_RETAIN_CAP {
        scratch.line_live_cur.shrink_to(LINE_LIVE_CHUNKS_RETAIN_CAP);
    }
    scratch.line_live_prev.clear();
    if scratch.line_live_prev.capacity() > LINE_LIVE_CHUNKS_RETAIN_CAP {
        scratch
            .line_live_prev
            .shrink_to(LINE_LIVE_CHUNKS_RETAIN_CAP);
    }
    scratch.line_live_next.clear();
    if scratch.line_live_next.capacity() > LINE_LIVE_CHUNKS_RETAIN_CAP {
        scratch
            .line_live_next
            .shrink_to(LINE_LIVE_CHUNKS_RETAIN_CAP);
    }
    scratch.token_hits.clear();
    if scratch.token_hits.capacity() > TOKEN_HITS_RETAIN_CAP {
        scratch.token_hits.shrink_to(TOKEN_HITS_RETAIN_CAP);
    }
    scratch.lexical_tokens.clear();
    if scratch.lexical_tokens.capacity() > LEXICAL_TOKENS_RETAIN_CAP {
        scratch.lexical_tokens.shrink_to(LEXICAL_TOKENS_RETAIN_CAP);
    }
    scratch.candidates.clear();
    if scratch.candidates.capacity() > CANDIDATES_RETAIN_CAP {
        scratch.candidates.shrink_to(CANDIDATES_RETAIN_CAP);
    }
}

/// Stateless walk-pass service composing screener, token-roots, and instrumentation.
pub(super) struct WalkPassService<Sc, Tr, I> {
    /// Stateless file and tree-level screener service.
    pub(super) screener: Sc,
    /// Stateless token-root prefilter and evaluator service.
    pub(super) token_roots: Tr,
    /// Performance instrumentation recorder.
    pub(super) instruments: I,
}

impl<Sc, Tr, I> WalkPassService<Sc, Tr, I>
where
    Sc: ScreenerServicePort,
    Tr: TokenRootsServicePort,
    I: Instruments,
{
    /// Construct a new stateless walk-pass service bound to `screener`, `token_roots`, and `instruments`.
    pub(super) const fn new(screener: Sc, token_roots: Tr, instruments: I) -> Self {
        Self {
            screener,
            token_roots,
            instruments,
        }
    }

    /// Resolve descent flags for syntax kinds outside the dense `kind_flags` table.
    #[cold]
    #[inline(never)]
    fn kind_flag_unknown(&self, scratch: &WalkPassScratch, kidx: usize) -> KindFlagBits {
        let flags = self.screener.file_flags(&scratch.screener);
        let desc_bit = if kidx < 1024 {
            flags
                .file_descend
                .0
                .get(kidx >> 6_u32)
                .is_some_and(|&word| (word & (1_u64 << (kidx & 63))) != 0)
        } else {
            flags.descend_unknown == Flag::Raised
        };
        KindFlagBits(if desc_bit { KF_DESCEND } else { 0_u8 })
    }

    /// Look up the combined activity/descent flags for `kind`.
    #[inline]
    fn kind_flag(&self, scratch: &WalkPassScratch, kind: KindBits) -> KindFlagBits {
        let kidx = usize::from(u16::from(kind));
        let active = self.screener.active_view(&scratch.screener);
        if let Some(&kf) = active.kind_flags.get(kidx) {
            return kf;
        }
        self.kind_flag_unknown(scratch, kidx)
    }

    /// Test whether clause `cid` is currently admitted in the active bitset.
    #[inline]
    pub(super) fn clause_bit_set(&self, scratch: &WalkPassScratch, cid: ClauseId) -> Flag {
        let active = self.screener.active_view(&scratch.screener);
        if active
            .admitted_bits
            .get(cid.0 >> 6_u32)
            .is_some_and(|word| (word.0 & (1_u64 << (cid.0 & 63))) != 0)
        {
            Flag::Raised
        } else {
            Flag::Lowered
        }
    }
}

impl<Sc, Tr, I> WalkPassServicePort for WalkPassService<Sc, Tr, I>
where
    Sc: ScreenerServicePort,
    Tr: TokenRootsServicePort,
    I: Instruments,
{
    type Session<
        'a,
        'p,
        T: SyntaxTreeServicePort + 'p,
        O: ExecutionObserver + 'p,
        MS: MatcherSessionServicePort<T::Node> + 'p,
        TDS: DecisionDagSessionServicePort<T::Node> + 'p,
    >
        = WalkPassReader<'a, 'p, Self, T, O, MS, TDS>
    where
        Self: 'p,
        'a: 'p;

    fn new_scratch(&self) -> WalkPassScratch {
        WalkPassScratch::new(self.screener.new_scratch(), self.token_roots.new_scratch())
    }

    fn screen_file(
        &self,
        scratch: &mut WalkPassScratch,
        program: &DirectProgram,
        file: FileContext<'_>,
        src: SourceBytes<'_>,
    ) -> Flag {
        self.instruments
            .measure(PointName::from(module_path!()), || {
                self.screener
                    .screen_file(&mut scratch.screener, program, file, src)
            })
    }

    fn file_flags(&self, scratch: &WalkPassScratch) -> FileScreenFlags {
        self.screener.file_flags(&scratch.screener)
    }

    fn mark_hit_rules(
        &self,
        scratch: &mut WalkPassScratch,
        program: &DirectProgram,
        published: &[DirectHit],
    ) -> Flag {
        self.screener
            .mark_hit_rules(&mut scratch.screener, program, published)
    }

    fn mark_hit_rules_with_spans(
        &self,
        scratch: &mut WalkPassScratch,
        program: &DirectProgram,
        published: &[DirectHit],
    ) -> Flag {
        self.screener
            .mark_hit_rules_with_spans(&mut scratch.screener, program, published)
    }

    fn execute_lexical_pass<L, O, F>(
        &self,
        scratch: &mut WalkPassScratch,
        lexical: &L,
        mut input: WalkPassInput<'_, '_, O>,
        hits: &mut HitSlab<LexicalNoNode>,
        on_chunk: F,
    ) -> Result<(), WalkError>
    where
        L: LexicalFileServicePort,
        O: ExecutionObserver,
        F: FnMut(&mut HitSlab<LexicalNoNode>) -> Result<(), WalkError>,
    {
        lexical::execute_lexical_pass(self, scratch, lexical, &mut input, hits, on_chunk)
    }
}

/// Per-pass preorder visitor borrowing stateless `Owner`, worker `scratch`, live syntax `tree`,
/// matcher session, and trie session, monomorphized over zero-cost `O: ExecutionObserver`.
pub(super) struct WalkPassReader<'a, 'p, Owner, T: SyntaxTreeServicePort, O, MS, TDS> {
    /// Immutable borrow of the stateless walk-pass service.
    pub(super) owner: &'p Owner,
    /// Mutable borrow of per-worker reusable pass scratch buffers.
    pub(super) scratch: &'p mut WalkPassScratch,
    /// Borrow of the live native syntax tree.
    pub(super) tree: &'p T,
    /// Active structural matcher session for `tree`.
    pub(super) matcher: &'p mut MS,
    /// Active trie dispatch session for `tree`.
    pub(super) decision_dag: &'p mut TDS,
    /// Per-pass program, source, and zero-cost observer inputs.
    pub(super) input: WalkPassInput<'a, 'p, O>,
    /// Current walk phase (emit or exclude).
    pub(super) phase: WalkPhase,
    /// Computed token-root scan plan for the active pass.
    pub(super) token_plan: TokenRootPlan,
    /// Raised when any active clause requires maintaining the ancestor stack.
    needs_ancestors: Flag,
    /// Raised during Phase-2 exclude walks when subtree span pruning is active.
    exclude_span_pruned: Flag,
    /// Accumulated structural hits for the active pass (swapped with caller's `HitSlab`).
    pub(super) hits: HitSlab<T::Node>,
    /// Active ancestor stack along the current preorder path.
    pub(super) ancestors: Vec<AncestorFrame<T::Node>>,
    /// Raised when `scratch.anc_kind_counts` is actively maintained on ancestor push/pop.
    track_anc_counts: Flag,
    /// Scratch ancestor buffer used by matcher semantic-edge lookups.
    pub(super) extra_anc: Vec<AncestorFrame<T::Node>>,
    /// Reusable per-node buffer of prefix-proven DAG resume handoffs.
    pub(super) dag_resumes: Vec<DagResumeHit<T::Node>>,
    /// Scratch node buffer populated by `tree.binding_nodes` during indexed binding-root dispatch.
    pub(super) binding_nodes: Vec<T::Node>,
    /// Current preorder nesting depth.
    walk_depth: Count,
    /// Depth at which token-root subtree pruning became active (0 if unpruned).
    token_pruned_depth: Count,
    /// Kind mask of AST nodes whose spans are recorded for line spatial filtering.
    pub(super) active_spatial_mask: KindMask,
    /// Raised when any active line clause uses a spatial filter.
    pub(super) has_spatial: Flag,
    /// Latched release-mode balance state propagated to `WalkError::Library` on corruption.
    balance: WalkBalanceState,
    /// Bitmask of scoped ancestor guards used by admitted clauses in the current pass.
    pub(super) live_guards_mask: u64,
    /// Kind mask of AST nodes that trigger at least one live scoped ancestor guard.
    pub(super) guard_trigger_mask: KindMask,
    /// Bitmask of scoped ancestor guards currently active on the walk ancestor stack.
    pub(super) active_guards: u64,
    /// Active nesting depth counter per scoped ancestor guard (`0..64`).
    pub(super) guard_depths: [u32; 64],
    /// Unwind stack recording `(walk_depth, guard_id)` pairs to decrement on `leave`.
    pub(super) guard_undo: Vec<(Count, u8)>,
    /// Reusable scratch hit slab for evaluating zero-capture scoped ancestor guard VMs.
    pub(super) guard_hits: HitSlab<T::Node>,
}

impl<Sc, Tr, I, T, O, MS, TDS> WalkPassReader<'_, '_, WalkPassService<Sc, Tr, I>, T, O, MS, TDS>
where
    T: SyntaxTreeServicePort,
{
    /// Push one ancestor frame onto `self.ancestors` and update `scratch.anc_kind_counts` in O(1).
    #[inline]
    fn push_ancestor(&mut self, node: T::Node, kind: KindBits) -> Result<(), WalkError> {
        self.ancestors.push(AncestorFrame { node, kind });
        if self.track_anc_counts == Flag::Raised {
            let kidx = usize::from(u16::from(kind));
            if kidx >= self.scratch.anc_kind_counts.len() {
                self.scratch.anc_kind_counts.resize(kidx + 1, 0);
            }
            let slot = self
                .scratch
                .anc_kind_counts
                .get_mut(kidx)
                .ok_or(WalkError::Library)?;
            *slot = slot.checked_add(1).ok_or(WalkError::Library)?;
        }
        Ok(())
    }

    /// Pop the top ancestor frame from `self.ancestors` and decrement `scratch.anc_kind_counts`.
    #[inline]
    fn pop_ancestor(&mut self, node: T::Node) -> Result<(), WalkError> {
        let popped = self.ancestors.pop().ok_or(WalkError::Library)?;
        if popped.node != node {
            return Err(WalkError::Library);
        }
        if self.track_anc_counts == Flag::Raised {
            let kidx = usize::from(u16::from(popped.kind));
            let slot = self
                .scratch
                .anc_kind_counts
                .get_mut(kidx)
                .ok_or(WalkError::Library)?;
            *slot = slot.checked_sub(1).ok_or(WalkError::Library)?;
        }
        Ok(())
    }
}

impl<'a, 'p, Owner, T: SyntaxTreeServicePort, O, MS, TDS>
    From<(
        &'p Owner,
        &'p mut WalkPassScratch,
        &'p T,
        &'p mut MS,
        &'p mut TDS,
        WalkPassInput<'a, 'p, O>,
    )> for WalkPassReader<'a, 'p, Owner, T, O, MS, TDS>
{
    fn from(
        (owner, scratch, tree, matcher, decision_dag, input): (
            &'p Owner,
            &'p mut WalkPassScratch,
            &'p T,
            &'p mut MS,
            &'p mut TDS,
            WalkPassInput<'a, 'p, O>,
        ),
    ) -> Self {
        Self {
            owner,
            scratch,
            tree,
            matcher,
            decision_dag,
            input,
            phase: WalkPhase::Emit,
            token_plan: TokenRootPlan {
                check_tokens: Flag::Lowered,
                selection: TokenSelection::Only(KindMask::EMPTY),
                owner_kind_mask: KindMask::EMPTY,
                all_owners_eligible: Flag::Lowered,
                has_flat_tokens: Flag::Lowered,
                flat_selection: TokenSelection::Only(KindMask::EMPTY),
            },
            needs_ancestors: Flag::Lowered,
            exclude_span_pruned: Flag::Lowered,
            hits: HitSlab::new(),
            ancestors: Vec::new(),
            track_anc_counts: Flag::Lowered,
            extra_anc: Vec::new(),
            dag_resumes: Vec::new(),
            binding_nodes: Vec::new(),
            walk_depth: Count(0),
            token_pruned_depth: Count(0),
            active_spatial_mask: KindMask::EMPTY,
            has_spatial: Flag::Lowered,
            balance: WalkBalanceState::Balanced,
            live_guards_mask: 0,
            guard_trigger_mask: KindMask::EMPTY,
            active_guards: 0,
            guard_depths: [0; 64],
            guard_undo: Vec::new(),
            guard_hits: HitSlab::new(),
        }
    }
}

impl<
    Sc: ScreenerServicePort,
    Tr: TokenRootsServicePort,
    I: Instruments,
    T: SyntaxTreeServicePort,
    O: ExecutionObserver,
    MS: MatcherSessionServicePort<T::Node>,
    TDS: DecisionDagSessionServicePort<T::Node>,
> WalkPassSessionServicePort<T::Node>
    for WalkPassReader<'_, '_, WalkPassService<Sc, Tr, I>, T, O, MS, TDS>
{
    fn prepare_emit(&mut self, program: &DirectProgram) -> TokenRootPlan {
        let start = self
            .owner
            .instruments
            .enter(PointName::from(module_path!()));
        self.owner
            .token_roots
            .reset_file(&mut self.scratch.token_roots);
        self.scratch.line_starts.clear();
        if self.scratch.line_starts.capacity() > LINE_STARTS_RETAIN_CAP {
            self.scratch.line_starts.shrink_to(LINE_STARTS_RETAIN_CAP);
        }
        let mut tbl =
            Sc::TableSession::from((&self.owner.screener, &mut self.scratch.screener, self.tree));
        let plan = tbl.prepare_tables(program, self.input.source);
        self.owner.instruments.leave(start, &[]);
        plan
    }

    fn prepare_exclude(&mut self, program: &DirectProgram) -> ExcludePlan {
        let mut tbl =
            Sc::TableSession::from((&self.owner.screener, &mut self.scratch.screener, self.tree));
        tbl.prepare_exclude_tables(program, self.input.source)
    }

    #[inline]
    fn visit_active(
        &mut self,
        node: T::Node,
        facts: NodeFacts,
        kidx: Count,
        kf: KindFlagBits,
        dispatch: ActiveDispatch,
    ) -> Result<(), WalkError> {
        visit::visit_active(self, node, facts, kidx, kf, dispatch)
    }

    fn execute_pass<F>(
        &mut self,
        phase: WalkPhase,
        token_plan: TokenRootPlan,
        hits: &mut HitSlab<T::Node>,
        mut on_chunk: F,
    ) -> Result<(), WalkError>
    where
        F: FnMut(&mut HitSlab<T::Node>) -> Result<(), WalkError>,
    {
        if self
            .owner
            .screener
            .active_view(&self.scratch.screener)
            .has_any_active_clauses
            == Flag::Lowered
        {
            return Ok(());
        }
        self.phase = phase;
        self.token_plan = token_plan;
        reset_pass_scratch(self.scratch);
        self.ancestors.clear();
        if self.ancestors.capacity() > ANCESTORS_RETAIN_CAP {
            self.ancestors.shrink_to(ANCESTORS_RETAIN_CAP);
        }
        self.track_anc_counts = self.input.program.body.has_anc_count_queries;
        self.extra_anc.clear();
        if self.extra_anc.capacity() > ANCESTORS_RETAIN_CAP {
            self.extra_anc.shrink_to(ANCESTORS_RETAIN_CAP);
        }
        self.dag_resumes.clear();
        if self.dag_resumes.capacity() > DAG_RESUMES_RETAIN_CAP {
            self.dag_resumes.shrink_to(DAG_RESUMES_RETAIN_CAP);
        }
        self.binding_nodes.clear();
        self.walk_depth = Count(0);
        self.token_pruned_depth = Count(0);
        self.balance = WalkBalanceState::Balanced;
        self.needs_ancestors = self
            .owner
            .screener
            .file_flags(&self.scratch.screener)
            .file_needs_ancestors;
        self.exclude_span_pruned = if matches!(phase, WalkPhase::Exclude)
            && self
                .owner
                .screener
                .active_view(&self.scratch.screener)
                .has_exclude_hit_spans
                == Flag::Raised
        {
            Flag::Raised
        } else {
            Flag::Lowered
        };
        guards::prepare_live_guards(self);
        let has_active_lines = post_walk::prepare_active_lines(self);
        let t_walk = self
            .input
            .observer
            .stamp(|| self.owner.instruments.now_ns());
        let need_preorder = self.token_plan.check_tokens == Flag::Raised
            || self.has_spatial == Flag::Raised
            || self
                .owner
                .screener
                .active_view(&self.scratch.screener)
                .kind_flags
                .iter()
                .any(|kf| (kf.0 & KF_ACTIVE) != 0);
        mem::swap(&mut self.hits, hits);
        let walk_res = if need_preorder {
            let tree = self.tree;
            let mut visitor = stream::StreamingWalkVisitor {
                reader: &mut *self,
                on_chunk: &mut on_chunk,
            };
            T::Preorder::from((tree, &mut visitor)).run()
        } else {
            Ok(())
        };
        let outcome = match walk_res {
            Err(err) => Err(err),
            Ok(()) => {
                if self.balance == WalkBalanceState::Corrupted
                    || self.walk_depth.0 != 0
                    || !self.ancestors.is_empty()
                {
                    Err(WalkError::Library)
                } else {
                    if matches!(phase, WalkPhase::Emit)
                        && !self.input.program.body.binding_root_clauses.is_empty()
                    {
                        binding_root::run_binding_root_clauses(self, &mut on_chunk)?;
                    }
                    post_walk::run_post_walk(self, &token_plan, has_active_lines, &mut on_chunk)
                }
            }
        };
        mem::swap(&mut self.hits, hits);
        if outcome.is_ok() {
            self.input
                .observer
                .on_total_walk_end(t_walk, || self.owner.instruments.now_ns());
        }
        outcome
    }
}
