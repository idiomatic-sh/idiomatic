//! Profiled `WalkPassServicePort` implementation driving zero-copy preorder matching.

mod lines;
mod post_walk;
mod profile;
pub(crate) mod stream;
mod visit;

use self::lines::{SpatialSetCache, span_contains_any_rule_hit, span_contains_any_tok};
use super::interface::{WalkPassServicePort, WalkPassSessionServicePort};
use super::types::{PassClock, PassNodeSession, PassStamp, SpatialSpan, WalkPassInput};
use crate::direct_match::concepts::matcher::interface::MatcherSessionServicePort;
use crate::direct_match::concepts::screener::constants::{KF_ACTIVE, KF_DESCEND};
use crate::direct_match::concepts::screener::interface::{
    ScreenerServicePort, ScreenerTableSessionServicePort as _,
};
use crate::direct_match::concepts::screener::types::{ExcludePlan, TokenRootPlan};
use crate::direct_match::concepts::token_roots::interface::{TokenRootHit, TokenRootsServicePort};
use crate::direct_match::concepts::trie_dispatch::interface::TrieDispatchSessionServicePort;
use crate::direct_match::concepts::vm_ir::schema::{TRIE_EMPTY, TrieId};
use crate::direct_match::schema::hit_slab::HitSlab;
use crate::direct_match::schema::{
    ClauseId, DirectHit, DirectProgram, FileContext, FileScreenFlags, KindFlagBits,
    MatcherBreakdown, Nanos, SourceBytes,
};
use crate::direct_walk::schema::AncestorFrame;
use crate::walk_runner::types::{ActiveDispatch, WalkPhase, WalkProfile};
use instrumentation::{Instruments, PointName};
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_tree::interface::{
    PreorderVisitorServicePort, PreorderWalkServicePort as _, SyntaxTreeServicePort,
};
use ryo_language::walk::concepts::syntax_tree::schema::{
    KindMask, NodeFacts, NodeInterest, SyntaxToken, TokenSelection, WalkDecision,
};
use ryo_language::{ByteSpan, Count, Flag, KindBits};
use std::mem;

/// Test whether an ASCII byte is present in a 128-bit ASCII bitset.
#[inline]
fn ascii_mask_contains(mask: &[u64; 2], byte: u8) -> Flag {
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
fn slice_span(src: SourceBytes<'_>, span: ByteSpan) -> Result<SourceBytes<'_>, WalkError> {
    let Ok(lo) = usize::try_from(span.start.0) else {
        return Err(WalkError::Library);
    };
    let Ok(hi) = usize::try_from(span.end.0) else {
        return Err(WalkError::Library);
    };
    src.0.get(lo..hi).map(SourceBytes).ok_or(WalkError::Library)
}

/// Test whether a trie node identifier is the empty sentinel.
#[inline]
const fn trie_is_empty(id: TrieId) -> Flag {
    if id.0 == TRIE_EMPTY.0 {
        Flag::Raised
    } else {
        Flag::Lowered
    }
}

/// Maximum retained capacity for reusable line-start offsets across files.
const LINE_STARTS_RETAIN_CAP: usize = 8_192;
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

/// Stateful per-worker walk-pass service holding screener, token-roots, and scratch buffers.
pub(super) struct WalkPassService<Sc, Tr, I> {
    /// File and tree-level screener service.
    screener: Sc,
    /// Token-root prefilter and evaluator service.
    token_roots: Tr,
    /// Performance instrumentation recorder.
    instruments: I,
    /// Reusable per-file line-start byte offset cache.
    line_starts: Vec<Count>,
    /// Reusable candidate clause buffer populated by trie dispatch.
    candidates: Vec<ClauseId>,
    /// Reusable active line-clause buffer populated once per pass.
    active_lines: Vec<ClauseId>,
    /// Reusable incremental O(1) per-`KindBits` ancestor counts persisted across files.
    anc_kind_counts: Vec<u32>,
    /// Reusable collected AST spans used for line spatial filtering across files.
    spatial_spans: Vec<SpatialSpan>,
    /// Reusable per-file line tokens buffer avoiding per-file `Vec<SyntaxToken>` allocations.
    line_tokens: Vec<SyntaxToken>,
    /// Reusable live regex chunk indices for `line_dispatch`.
    line_live_cur: Vec<usize>,
    /// Reusable live regex chunk indices for `line_prev_dispatch`.
    line_live_prev: Vec<usize>,
    /// Reusable live regex chunk indices for `line_next_dispatch`.
    line_live_next: Vec<usize>,
    /// Reusable lifetime-free token-root hit buffer persisted across files on this worker.
    token_hits: Vec<TokenRootHit>,
    /// Reusable spatial containment CSR cache avoiding per-file spatial allocation churn.
    spatial_cache: SpatialSetCache,
}

impl<Sc, Tr, I> WalkPassService<Sc, Tr, I>
where
    Sc: ScreenerServicePort,
    Tr: TokenRootsServicePort,
    I: Instruments,
{
    /// Construct a new walk-pass service bound to `screener`, `token_roots`, and `instruments`.
    pub(super) fn new(screener: Sc, token_roots: Tr, instruments: I) -> Self {
        Self {
            screener,
            token_roots,
            instruments,
            line_starts: Vec::new(),
            candidates: Vec::with_capacity(16),
            active_lines: Vec::new(),
            anc_kind_counts: Vec::new(),
            spatial_spans: Vec::new(),
            line_tokens: Vec::new(),
            line_live_cur: Vec::new(),
            line_live_prev: Vec::new(),
            line_live_next: Vec::new(),
            token_hits: Vec::new(),
            spatial_cache: SpatialSetCache::empty(),
        }
    }

    /// Clear and capacity-cap reusable per-pass scratch buffers before starting a pass.
    fn reset_pass_scratch(&mut self) {
        self.anc_kind_counts.clear();
        if self.anc_kind_counts.capacity() > ANC_KIND_COUNTS_RETAIN_CAP {
            self.anc_kind_counts.shrink_to(ANC_KIND_COUNTS_RETAIN_CAP);
        }
        self.spatial_spans.clear();
        if self.spatial_spans.capacity() > SPATIAL_SPANS_RETAIN_CAP {
            self.spatial_spans.shrink_to(SPATIAL_SPANS_RETAIN_CAP);
        }
        self.active_lines.clear();
        if self.active_lines.capacity() > ACTIVE_LINES_RETAIN_CAP {
            self.active_lines.shrink_to(ACTIVE_LINES_RETAIN_CAP);
        }
        self.line_tokens.clear();
        if self.line_tokens.capacity() > LINE_TOKENS_RETAIN_CAP {
            self.line_tokens.shrink_to(LINE_TOKENS_RETAIN_CAP);
        }
        self.line_live_cur.clear();
        if self.line_live_cur.capacity() > LINE_LIVE_CHUNKS_RETAIN_CAP {
            self.line_live_cur.shrink_to(LINE_LIVE_CHUNKS_RETAIN_CAP);
        }
        self.line_live_prev.clear();
        if self.line_live_prev.capacity() > LINE_LIVE_CHUNKS_RETAIN_CAP {
            self.line_live_prev.shrink_to(LINE_LIVE_CHUNKS_RETAIN_CAP);
        }
        self.line_live_next.clear();
        if self.line_live_next.capacity() > LINE_LIVE_CHUNKS_RETAIN_CAP {
            self.line_live_next.shrink_to(LINE_LIVE_CHUNKS_RETAIN_CAP);
        }
        self.token_hits.clear();
        if self.token_hits.capacity() > TOKEN_HITS_RETAIN_CAP {
            self.token_hits.shrink_to(TOKEN_HITS_RETAIN_CAP);
        }
    }

    /// Resolve descent flags for syntax kinds outside the dense `kind_flags` table.
    #[cold]
    #[inline(never)]
    fn kind_flag_unknown(&self, kidx: usize) -> KindFlagBits {
        let flags = self.screener.file_flags();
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
    fn kind_flag(&self, kind: KindBits) -> KindFlagBits {
        let kidx = usize::from(u16::from(kind));
        let active = self.screener.active_view();
        if let Some(&kf) = active.kind_flags.get(kidx) {
            return kf;
        }
        self.kind_flag_unknown(kidx)
    }

    /// Test whether clause `cid` is currently admitted in the active bitset.
    #[inline]
    fn clause_bit_set(&self, cid: ClauseId) -> Flag {
        let active = self.screener.active_view();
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

    /// Capture a nanosecond timestamp when `profile` is `WalkProfile::Profiled`.
    #[inline]
    fn stamp(&self, profile: &WalkProfile<'_>) -> PassStamp {
        match profile {
            WalkProfile::Quiet => PassStamp::Unobserved,
            WalkProfile::Profiled(_) => PassStamp::Recorded(Nanos(self.instruments.now_ns())),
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
        MS: MatcherSessionServicePort<T::Node> + 'p,
        TDS: TrieDispatchSessionServicePort<T::Node> + 'p,
    >
        = WalkPassReader<'a, 'p, Self, T, MS, TDS>
    where
        Self: 'p,
        'a: 'p;

    fn screen_file(
        &mut self,
        program: &DirectProgram,
        file: FileContext<'_>,
        src: SourceBytes<'_>,
    ) -> Flag {
        self.instruments
            .measure(PointName::from(module_path!()), || {
                self.screener.screen_file(program, file, src)
            })
    }

    fn file_flags(&self) -> FileScreenFlags {
        self.screener.file_flags()
    }

    fn mark_hit_rules(&mut self, program: &DirectProgram, published: &[DirectHit]) -> Flag {
        self.screener.mark_hit_rules(program, published)
    }

    fn mark_hit_rules_with_spans(
        &mut self,
        program: &DirectProgram,
        published: &[DirectHit],
    ) -> Flag {
        self.screener.mark_hit_rules_with_spans(program, published)
    }
}

/// Per-pass preorder visitor borrowing generic `Owner`, one syntax tree, one matcher session, and one trie session.
pub(super) struct WalkPassReader<'a, 'p, Owner, T: SyntaxTreeServicePort, MS, TDS> {
    /// Mutable borrow of the owning walk-pass service.
    owner: &'p mut Owner,
    /// Borrow of the live native syntax tree.
    tree: &'p T,
    /// Active structural matcher session for `tree`.
    matcher: &'p mut MS,
    /// Active trie dispatch session for `tree`.
    trie_dispatch: &'p mut TDS,
    /// Per-pass program, source, and profiling inputs.
    input: WalkPassInput<'a, 'p>,
    /// Current walk phase (emit or exclude).
    phase: WalkPhase,
    /// Computed token-root scan plan for the active pass.
    token_plan: TokenRootPlan,
    /// Raised when any active clause requires maintaining the ancestor stack.
    needs_ancestors: Flag,
    /// Raised during Phase-2 exclude walks when subtree span pruning is active.
    exclude_span_pruned: Flag,
    /// Accumulated structural hits for the active pass (swapped with caller's `HitSlab`).
    hits: HitSlab<T::Node>,
    /// Active ancestor stack along the current preorder path.
    ancestors: Vec<AncestorFrame<T::Node>>,
    /// Raised when `owner.anc_kind_counts` is actively maintained on ancestor push/pop.
    track_anc_counts: Flag,
    /// Scratch ancestor buffer used by matcher semantic-edge lookups.
    extra_anc: Vec<AncestorFrame<T::Node>>,
    /// Current preorder nesting depth.
    walk_depth: Count,
    /// Depth at which token-root subtree pruning became active (0 if unpruned).
    token_pruned_depth: Count,
    /// Kind mask of AST nodes whose spans are recorded for line spatial filtering.
    active_spatial_mask: KindMask,
    /// Raised when any active line clause uses a spatial filter.
    has_spatial: Flag,
    /// Latched release-mode balance state propagated to `WalkError::Library` on corruption.
    balance: WalkBalanceState,
}

impl<Owner, T: SyntaxTreeServicePort, MS, TDS> WalkPassReader<'_, '_, Owner, T, MS, TDS> {
    /// Create a fresh per-node matcher timing clock matching the active profile mode.
    #[inline]
    fn new_clock(&self) -> PassClock {
        match self.input.profile {
            WalkProfile::Quiet => PassClock::Unobserved,
            WalkProfile::Profiled(_) => PassClock::Recorded(MatcherBreakdown::empty()),
        }
    }
}

impl<Sc, Tr, I, T, MS, TDS> WalkPassReader<'_, '_, WalkPassService<Sc, Tr, I>, T, MS, TDS>
where
    T: SyntaxTreeServicePort,
{
    /// Push one ancestor frame onto `self.ancestors` and update `owner.anc_kind_counts` in O(1).
    #[inline]
    fn push_ancestor(&mut self, node: T::Node, kind: KindBits) -> Result<(), WalkError> {
        self.ancestors.push(AncestorFrame { node, kind });
        if self.track_anc_counts == Flag::Raised {
            let kidx = usize::from(u16::from(kind));
            if kidx >= self.owner.anc_kind_counts.len() {
                self.owner.anc_kind_counts.resize(kidx + 1, 0);
            }
            let slot = self
                .owner
                .anc_kind_counts
                .get_mut(kidx)
                .ok_or(WalkError::Library)?;
            *slot = slot.checked_add(1).ok_or(WalkError::Library)?;
        }
        Ok(())
    }

    /// Pop the top ancestor frame from `self.ancestors` and decrement `owner.anc_kind_counts` with checked release checks.
    #[inline]
    fn pop_ancestor(&mut self, node: T::Node) -> Result<(), WalkError> {
        let popped = self.ancestors.pop().ok_or(WalkError::Library)?;
        if popped.node != node {
            return Err(WalkError::Library);
        }
        if self.track_anc_counts == Flag::Raised {
            let kidx = usize::from(u16::from(popped.kind));
            let slot = self
                .owner
                .anc_kind_counts
                .get_mut(kidx)
                .ok_or(WalkError::Library)?;
            *slot = slot.checked_sub(1).ok_or(WalkError::Library)?;
        }
        Ok(())
    }
}

impl<'a, 'p, Owner, T: SyntaxTreeServicePort, MS, TDS>
    From<(
        &'p mut Owner,
        &'p T,
        &'p mut MS,
        &'p mut TDS,
        WalkPassInput<'a, 'p>,
    )> for WalkPassReader<'a, 'p, Owner, T, MS, TDS>
{
    fn from(
        (owner, tree, matcher, trie_dispatch, input): (
            &'p mut Owner,
            &'p T,
            &'p mut MS,
            &'p mut TDS,
            WalkPassInput<'a, 'p>,
        ),
    ) -> Self {
        Self {
            owner,
            tree,
            matcher,
            trie_dispatch,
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
            walk_depth: Count(0),
            token_pruned_depth: Count(0),
            active_spatial_mask: KindMask::EMPTY,
            has_spatial: Flag::Lowered,
            balance: WalkBalanceState::Balanced,
        }
    }
}

impl<
    Sc: ScreenerServicePort,
    Tr: TokenRootsServicePort,
    I: Instruments,
    T: SyntaxTreeServicePort,
    MS: MatcherSessionServicePort<T::Node>,
    TDS: TrieDispatchSessionServicePort<T::Node>,
> WalkPassSessionServicePort<T::Node>
    for WalkPassReader<'_, '_, WalkPassService<Sc, Tr, I>, T, MS, TDS>
{
    fn prepare_emit(&mut self, program: &DirectProgram) -> TokenRootPlan {
        let start = self
            .owner
            .instruments
            .enter(PointName::from(module_path!()));
        self.owner.token_roots.reset_file();
        self.owner.line_starts.clear();
        if self.owner.line_starts.capacity() > LINE_STARTS_RETAIN_CAP {
            self.owner.line_starts.shrink_to(LINE_STARTS_RETAIN_CAP);
        }
        let mut tbl = Sc::TableSession::from((&mut self.owner.screener, self.tree));
        let plan = tbl.prepare_tables(program, self.input.source);
        self.owner.instruments.leave(start, &[]);
        plan
    }

    fn prepare_exclude(&mut self, program: &DirectProgram) -> ExcludePlan {
        let mut tbl = Sc::TableSession::from((&mut self.owner.screener, self.tree));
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
        if let WalkProfile::Quiet = self.input.profile {
            return visit::visit_active_quiet(self, node, facts, kidx, kf, dispatch);
        }
        visit::visit_active_profiled(self, node, facts, kidx, kf, dispatch)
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
        self.phase = phase;
        self.token_plan = token_plan;
        self.owner.reset_pass_scratch();
        self.ancestors.clear();
        if self.ancestors.capacity() > ANCESTORS_RETAIN_CAP {
            self.ancestors.shrink_to(ANCESTORS_RETAIN_CAP);
        }
        self.track_anc_counts = self.input.program.body.has_anc_count_queries;
        self.extra_anc.clear();
        if self.extra_anc.capacity() > ANCESTORS_RETAIN_CAP {
            self.extra_anc.shrink_to(ANCESTORS_RETAIN_CAP);
        }
        self.walk_depth = Count(0);
        self.token_pruned_depth = Count(0);
        self.balance = WalkBalanceState::Balanced;
        self.needs_ancestors = self.owner.screener.file_flags().file_needs_ancestors;
        self.exclude_span_pruned = if matches!(phase, WalkPhase::Exclude)
            && self.owner.screener.active_view().has_exclude_hit_spans == Flag::Raised
        {
            Flag::Raised
        } else {
            Flag::Lowered
        };
        let has_active_lines = post_walk::prepare_active_lines(self);
        let t_walk = self.owner.stamp(self.input.profile);
        mem::swap(&mut self.hits, hits);
        let tree = self.tree;
        let walk_res = {
            let mut visitor = stream::StreamingWalkVisitor {
                reader: &mut *self,
                on_chunk: &mut on_chunk,
            };
            T::Preorder::from((tree, &mut visitor)).run()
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
                    post_walk::run_post_walk(self, &token_plan, has_active_lines, &mut on_chunk)
                }
            }
        };
        mem::swap(&mut self.hits, hits);
        if outcome.is_ok()
            && let (PassStamp::Recorded(start), WalkProfile::Profiled(prof)) =
                (t_walk, &mut *self.input.profile)
        {
            prof.walk.total_walk_ns += self.owner.instruments.now_ns().saturating_sub(start.0);
        }
        outcome
    }
}

impl<
    Sc: ScreenerServicePort,
    Tr: TokenRootsServicePort,
    I: Instruments,
    T: SyntaxTreeServicePort,
    MS: MatcherSessionServicePort<T::Node>,
    TDS: TrieDispatchSessionServicePort<T::Node>,
> PreorderVisitorServicePort<T::Node>
    for WalkPassReader<'_, '_, WalkPassService<Sc, Tr, I>, T, MS, TDS>
{
    #[inline]
    fn interest(&self, kind: KindBits) -> NodeInterest {
        if matches!(self.input.profile, WalkProfile::Profiled(_))
            || (self.token_plan.check_tokens == Flag::Raised && self.token_pruned_depth.0 == 0)
            || (self.has_spatial == Flag::Raised && self.active_spatial_mask[kind] == Flag::Raised)
        {
            return NodeInterest::Visit;
        }
        let kf = self.owner.kind_flag(kind);
        if (kf.0 & (KF_ACTIVE | KF_DESCEND)) == 0 {
            NodeInterest::SkipSubtree
        } else if self.exclude_span_pruned == Flag::Raised {
            NodeInterest::Visit
        } else if (kf.0 & KF_ACTIVE) == 0 {
            if self.needs_ancestors == Flag::Lowered {
                NodeInterest::DescendOnly
            } else {
                NodeInterest::AncestorsOnly
            }
        } else {
            NodeInterest::Visit
        }
    }

    #[inline]
    fn enter(&mut self, node: T::Node, facts: NodeFacts) -> Result<WalkDecision, WalkError> {
        if self.balance == WalkBalanceState::Corrupted {
            return Err(WalkError::Library);
        }
        if self.exclude_span_pruned == Flag::Raised
            && span_contains_any_tok(
                facts.span,
                self.owner.screener.active_view().exclude_hit_spans,
            ) == Flag::Lowered
        {
            return Ok(WalkDecision::SkipSubtree);
        }
        if self.has_spatial == Flag::Raised && self.active_spatial_mask[facts.kind] == Flag::Raised
        {
            self.owner.spatial_spans.push(SpatialSpan {
                kind: facts.kind,
                span: facts.span,
            });
        }
        let kidx = Count(usize::from(u16::from(facts.kind)));
        let kf = self.owner.kind_flag(facts.kind);
        let has_n = if (kf.0 & KF_ACTIVE) != 0 {
            Flag::Raised
        } else {
            Flag::Lowered
        };
        let mut chk_t = TokenSpanMatch::None;
        let mut pruned_here = Flag::Lowered;
        if self.token_plan.check_tokens == Flag::Raised && self.token_pruned_depth.0 == 0 {
            let active = self.owner.screener.active_view();
            let may_hit = span_contains_any_tok(facts.span, active.active_tok_spans);
            if may_hit == Flag::Raised {
                chk_t = TokenSpanMatch::Overlaps;
            } else {
                pruned_here = Flag::Raised;
            }
        }
        let eval_tok_here = if chk_t == TokenSpanMatch::Overlaps
            && (self.token_plan.all_owners_eligible == Flag::Raised
                || self.token_plan.owner_kind_mask[facts.kind] == Flag::Raised)
        {
            TokenSpanMatch::Overlaps
        } else {
            TokenSpanMatch::None
        };
        let profiled = matches!(self.input.profile, WalkProfile::Profiled(_));
        if profiled || has_n == Flag::Raised || eval_tok_here == TokenSpanMatch::Overlaps {
            let dispatch = classify_dispatch(kf, eval_tok_here);
            if let WalkProfile::Quiet = self.input.profile {
                visit::visit_active_quiet(self, node, facts, kidx, kf, dispatch)?;
            } else {
                visit::visit_active_profiled(self, node, facts, kidx, kf, dispatch)?;
            }
        }
        if (kf.0 & KF_DESCEND) != 0 || chk_t == TokenSpanMatch::Overlaps || profiled {
            self.walk_depth.0 += 1;
            if pruned_here == Flag::Raised {
                self.token_pruned_depth = self.walk_depth;
            }
            if self.needs_ancestors == Flag::Raised {
                self.push_ancestor(node, facts.kind)?;
            }
            Ok(WalkDecision::Descend)
        } else {
            Ok(WalkDecision::SkipSubtree)
        }
    }

    #[inline]
    fn enter_ancestor(&mut self, node: T::Node, kind: KindBits) -> Result<WalkDecision, WalkError> {
        if self.balance == WalkBalanceState::Corrupted {
            return Err(WalkError::Library);
        }
        let start = self
            .owner
            .instruments
            .enter(PointName::from(module_path!()));
        self.walk_depth.0 = self.walk_depth.0.checked_add(1).ok_or(WalkError::Library)?;
        let res = self.push_ancestor(node, kind);
        self.owner.instruments.leave(start, &[]);
        res?;
        Ok(WalkDecision::Descend)
    }

    #[inline]
    fn leave(&mut self, node: T::Node) {
        if self.token_pruned_depth == self.walk_depth {
            self.token_pruned_depth = Count(0);
        }
        match self.walk_depth.0.checked_sub(1) {
            Some(next) => self.walk_depth.0 = next,
            None => self.balance = WalkBalanceState::Corrupted,
        }
        if self.needs_ancestors == Flag::Raised && self.pop_ancestor(node).is_err() {
            self.balance = WalkBalanceState::Corrupted;
        }
    }

    #[inline]
    fn visit_leaf(&mut self, node: T::Node, facts: NodeFacts) -> Result<(), WalkError> {
        if self.balance == WalkBalanceState::Corrupted {
            return Err(WalkError::Library);
        }
        if self.exclude_span_pruned == Flag::Raised
            && span_contains_any_tok(
                facts.span,
                self.owner.screener.active_view().exclude_hit_spans,
            ) == Flag::Lowered
        {
            return Ok(());
        }
        if self.has_spatial == Flag::Raised && self.active_spatial_mask[facts.kind] == Flag::Raised
        {
            self.owner.spatial_spans.push(SpatialSpan {
                kind: facts.kind,
                span: facts.span,
            });
        }
        let kidx = Count(usize::from(u16::from(facts.kind)));
        let kf = self.owner.kind_flag(facts.kind);
        let has_n = if (kf.0 & KF_ACTIVE) != 0 {
            Flag::Raised
        } else {
            Flag::Lowered
        };
        let chk_t = if self.token_plan.check_tokens == Flag::Raised
            && self.token_pruned_depth.0 == 0
            && (self.token_plan.all_owners_eligible == Flag::Raised
                || self.token_plan.owner_kind_mask[facts.kind] == Flag::Raised)
        {
            let active = self.owner.screener.active_view();
            if span_contains_any_tok(facts.span, active.active_tok_spans) == Flag::Raised {
                TokenSpanMatch::Overlaps
            } else {
                TokenSpanMatch::None
            }
        } else {
            TokenSpanMatch::None
        };
        if matches!(self.input.profile, WalkProfile::Profiled(_))
            || has_n == Flag::Raised
            || chk_t == TokenSpanMatch::Overlaps
        {
            let dispatch = classify_dispatch(kf, chk_t);
            if let WalkProfile::Quiet = self.input.profile {
                visit::visit_active_quiet(self, node, facts, kidx, kf, dispatch)?;
            } else {
                visit::visit_active_profiled(self, node, facts, kidx, kf, dispatch)?;
            }
        }
        Ok(())
    }
}
