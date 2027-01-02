//! Stateless `WalkPassServicePort` implementation driving zero-copy preorder, binding-root, and lexical walks.

use super::interface::{WalkPassServicePort, WalkPassSessionServicePort};
use super::types::{
    EnterStep, LazyBytes, LexicalWalkBind, PassInput, PassNodeSession, PassScratch,
    PassSessionBind, WalkPassState,
};
use crate::direct_match::concepts::decision_dag::interface::{
    DagInput, DagOutput, DecisionDagSessionServicePort, ScopedGuardMask,
};
use crate::direct_match::concepts::matched_hits::schema::MatchedHits;
use crate::direct_match::concepts::matcher::interface::{
    MatcherLexicalSessionServicePort, MatcherSessionServicePort,
};
use crate::direct_match::concepts::matcher::types::{
    NodeStep, RootTokenCache, TokenRootAnchor, VmMatchTarget,
};
use crate::direct_match::concepts::screener::constants::KF_CACHE_TOKS;
use crate::direct_match::concepts::screener::interface::{
    ScreenerLexicalSessionServicePort as _, ScreenerServicePort,
    ScreenerTableSessionServicePort as _,
};
use crate::direct_match::concepts::screener::types::{ExcludePlan, TokenRootPlan};
use crate::direct_match::concepts::token_roots::interface::{
    FlatTokenInput, RootScanInput, TokenRootsLexicalSessionServicePort, TokenRootsServicePort,
    TokenRootsSessionServicePort,
};
use crate::direct_match::concepts::vm_ir::schema::{
    KindFlagBits, LexicalNoNode, Nanos, SourceBytes,
};
use crate::direct_match::schema::{DirectHit, DirectProgram, FileContext, FileScreenFlags};
use crate::direct_walk::schema::AncestorFrame;
use crate::walk_runner::types::{ActiveDispatch, WalkPhase};
use instrumentation::{Instruments, PointName};
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::lexical_file::interface::LexicalFileServicePort;
use ryo_language::walk::concepts::syntax_tree::interface::{
    PreorderVisitorServicePort, PreorderWalkServicePort as _, SyntaxTreeServicePort,
};
use ryo_language::walk::concepts::syntax_tree::schema::{NodeFacts, NodeInterest, WalkDecision};
use ryo_language::walk::concepts::tree_consumer::interface::TreeWalkServicePort;
use ryo_language::{Count, Flag, KindBits};

mod execute_pass;
mod guards;
mod lexical_run;
mod lines;
mod local_helpers;
mod post_walk;
mod visit_active;

/// Stateless walk-pass service composing screener, token-roots, and instrumentation.
pub(super) struct WalkPassService<Sc, Tr, I> {
    /// Stateless file and tree-level screener service.
    screener: Sc,
    /// Stateless token-root prefilter and evaluator service.
    token_roots: Tr,
    /// Performance instrumentation recorder.
    instruments: I,
}

impl<Sc: ScreenerServicePort, Tr: TokenRootsServicePort, I: Instruments>
    WalkPassService<Sc, Tr, I>
{
    /// Construct a new stateless walk-pass service bound to `screener`, `token_roots`, and `instruments`.
    pub(super) const fn new(screener: Sc, token_roots: Tr, instruments: I) -> Self {
        Self {
            screener,
            token_roots,
            instruments,
        }
    }
}

impl<Sc: ScreenerServicePort, Tr: TokenRootsServicePort, I: Instruments> WalkPassServicePort
    for WalkPassService<Sc, Tr, I>
{
    type Screener = Sc;
    type TokenRoots = Tr;
    type Kit = I;

    type Session<
        'a,
        'p,
        T: SyntaxTreeServicePort + 'p,
        MS: MatcherSessionServicePort<T::Node> + 'p,
        TDS: DecisionDagSessionServicePort<T::Node> + 'p,
        F: FnMut(&mut MatchedHits<T::Node>) -> Result<(), WalkError> + 'p,
    >
        = WalkPassSessionService<'a, 'p, Self, T, MS, TDS, F>
    where
        Self: 'p,
        'a: 'p;

    type LexicalWalk<
        'a,
        'p,
        L: LexicalFileServicePort + 'p,
        MS: MatcherLexicalSessionServicePort + 'p,
        F: FnMut(&mut MatchedHits<LexicalNoNode>) -> Result<(), WalkError> + 'p,
    >
        = WalkPassLexicalService<'a, 'p, Self, L, MS, F>
    where
        Self: 'p,
        'a: 'p;

    #[inline]
    fn screener(&self) -> &Sc {
        &self.screener
    }

    #[inline]
    fn token_roots(&self) -> &Tr {
        &self.token_roots
    }

    #[inline]
    fn pass_kit(&self) -> &I {
        &self.instruments
    }

    fn new_scratch(&self) -> PassScratch {
        guards::new_walk_pass_scratch(self.screener.new_scratch(), self.token_roots.new_scratch())
    }

    fn screen_file(
        &self,
        scratch: &mut PassScratch,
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

    fn file_flags(&self, scratch: &PassScratch) -> FileScreenFlags {
        self.screener.file_flags(&scratch.screener)
    }

    fn mark_hit_rules(
        &self,
        scratch: &mut PassScratch,
        program: &DirectProgram,
        published: &[DirectHit],
    ) -> Flag {
        self.screener
            .mark_hit_rules(&mut scratch.screener, program, published)
    }

    fn mark_hit_rules_with_spans(
        &self,
        scratch: &mut PassScratch,
        program: &DirectProgram,
        published: &[DirectHit],
    ) -> Flag {
        self.screener
            .mark_hit_rules_with_spans(&mut scratch.screener, program, published)
    }
}

/// Per-pass preorder session borrowing stateless `Owner`, worker `scratch`, live syntax `tree`,
/// matcher session, trie session, and streaming chunk callback.
pub(super) struct WalkPassSessionService<
    'a,
    'p,
    Owner: WalkPassServicePort,
    T: SyntaxTreeServicePort,
    MS,
    TDS,
    F,
> {
    /// Immutable borrow of the stateless walk-pass service.
    owner: &'p Owner,
    /// Borrowed performance instrumentation recorder.
    instruments: &'p Owner::Kit,
    /// Mutable borrow of per-worker reusable pass scratch buffers.
    scratch: &'p mut PassScratch,
    /// Borrow of the live native syntax tree.
    tree: &'p T,
    /// Active structural matcher session for `tree`.
    matcher: &'p mut MS,
    /// Active trie dispatch session for `tree`.
    decision_dag: &'p mut TDS,
    /// Per-pass program, source, and observer inputs.
    input: PassInput<'a, 'p>,
    /// Streaming chunk callback invoked whenever accumulated hits reach `HIT_SLAB_FLUSH_THRESHOLD`.
    on_chunk: F,
    /// Current walk phase (emit or exclude).
    phase: WalkPhase,
    /// Passive per-pass traversal, ancestor, hit-buffer, and scoped-guard state.
    state: WalkPassState<T::Node>,
}

impl<'a, 'p, Owner: WalkPassServicePort, T: SyntaxTreeServicePort, MS, TDS, F>
    WalkPassSessionService<'a, 'p, Owner, T, MS, TDS, F>
{
    /// Bind a walk-pass session from `instruments` and `PassSessionBind`.
    pub(super) fn new<Kit: Instruments>(
        instruments: &'p Kit,
        bind: PassSessionBind<'a, 'p, Owner, T, MS, TDS, F>,
    ) -> Self
    where
        Owner: WalkPassServicePort<Kit = Kit>,
    {
        Self {
            owner: bind.owner,
            instruments,
            scratch: bind.scratch,
            tree: bind.tree,
            matcher: bind.matcher,
            decision_dag: bind.decision_dag,
            input: bind.input,
            on_chunk: bind.on_chunk,
            phase: WalkPhase::Emit,
            state: guards::empty_walk_pass_state(),
        }
    }
}

impl<'a, 'p, Owner: WalkPassServicePort, T: SyntaxTreeServicePort, MS, TDS, F>
    From<PassSessionBind<'a, 'p, Owner, T, MS, TDS, F>>
    for WalkPassSessionService<'a, 'p, Owner, T, MS, TDS, F>
{
    fn from(bind: PassSessionBind<'a, 'p, Owner, T, MS, TDS, F>) -> Self {
        Self::new(bind.owner.pass_kit(), bind)
    }
}

impl<
    Sc: ScreenerServicePort,
    Tr: TokenRootsServicePort,
    I: Instruments,
    T: SyntaxTreeServicePort,
    MS: MatcherSessionServicePort<T::Node>,
    TDS: DecisionDagSessionServicePort<T::Node>,
    F: FnMut(&mut MatchedHits<T::Node>) -> Result<(), WalkError>,
> PreorderVisitorServicePort<T::Node>
    for WalkPassSessionService<'_, '_, WalkPassService<Sc, Tr, I>, T, MS, TDS, F>
{
    #[inline]
    fn interest(&self, kind: KindBits) -> NodeInterest {
        if self.state.token_plan.check_tokens == Flag::Raised
            && (self.state.token_plan.all_owners_eligible == Flag::Raised
                || self.state.token_plan.owner_kind_mask[kind] == Flag::Raised)
        {
            return NodeInterest::Visit;
        }
        self.compute_interest(kind)
    }

    #[inline]
    fn enter(&mut self, node: T::Node, facts: NodeFacts) -> Result<WalkDecision, WalkError> {
        let step = match self.enter_before_guards(node, facts)? {
            EnterStep::SkipSubtree => return Ok(WalkDecision::SkipSubtree),
            EnterStep::Proceed(step) => step,
        };
        if self.state.live_guards_mask.0 != 0 {
            self.run_scoped_guards(node, facts, step.kidx, step.next_depth)?;
        }
        self.enter_after_guards(node, facts.kind, step)
    }

    #[inline]
    fn enter_ancestor(&mut self, node: T::Node, kind: KindBits) -> Result<WalkDecision, WalkError> {
        self.enter_ancestor_node(node, kind)
    }

    #[inline]
    fn leave(&mut self, node: T::Node) {
        self.leave_node(node);
    }

    #[inline]
    fn visit_leaf(&mut self, node: T::Node, facts: NodeFacts) -> Result<(), WalkError> {
        self.visit_leaf_node(node, facts)
    }
}

impl<
    Sc: ScreenerServicePort,
    Tr: TokenRootsServicePort,
    I: Instruments,
    T: SyntaxTreeServicePort,
    MS: MatcherSessionServicePort<T::Node>,
    TDS: DecisionDagSessionServicePort<T::Node>,
    F: FnMut(&mut MatchedHits<T::Node>) -> Result<(), WalkError>,
> WalkPassSessionServicePort<T::Node>
    for WalkPassSessionService<'_, '_, WalkPassService<Sc, Tr, I>, T, MS, TDS, F>
{
    fn prepare_emit(&mut self, program: &DirectProgram) -> TokenRootPlan {
        let start = self.instruments.enter(PointName::from(module_path!()));
        TokenRootsServicePort::reset_file(&self.owner.token_roots, &mut self.scratch.token_roots);
        self.scratch.clear_line_starts();
        let mut tbl =
            Sc::TableSession::from((&self.owner.screener, &mut self.scratch.screener, self.tree));
        let plan = tbl.prepare_tables(program);
        self.instruments.leave(start, &[]);
        plan
    }

    fn prepare_exclude(&mut self, program: &DirectProgram) -> ExcludePlan {
        TokenRootsServicePort::reset_file(&self.owner.token_roots, &mut self.scratch.token_roots);
        let mut tbl =
            Sc::TableSession::from((&self.owner.screener, &mut self.scratch.screener, self.tree));
        tbl.prepare_exclude_tables(program)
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
        let started = self.prof_now();
        self.input.on_visit_enter(kidx);
        let trie_id = post_walk::select_kind_trie(
            self.owner.screener.active_view(&self.scratch.screener),
            kidx,
            dispatch,
        );
        let run_n = local_helpers::trie_is_empty(trie_id) == Flag::Lowered;
        let chk_t = matches!(dispatch, ActiveDispatch::TokenOnly | ActiveDispatch::Both);
        let cache_mode = if (kf.0 & KF_CACHE_TOKS) != 0 {
            RootTokenCache::Cache
        } else {
            RootTokenCache::Direct
        };
        let (program, source) = (self.input.program, self.input.source);
        if run_n {
            let mut lazy_bytes = LazyBytes::Unloaded;
            let mut hits = self.state.take_pass_hits();
            let res = (|| -> Result<(), WalkError> {
                let loop_started = self.prof_now();
                let nbytes = lazy_bytes.ensure(source, facts.span)?;
                let hits_before = hits.headers.len();
                let active = self.owner.screener.active_view(&self.scratch.screener);
                self.decision_dag.dispatch(
                    active,
                    DagInput {
                        program,
                        source,
                        ancestors: &self.state.ancestors,
                        root: node,
                        root_facts: facts,
                        nbytes,
                        trie_id,
                        active_guards: ScopedGuardMask(self.state.active_guards.0),
                    },
                    DagOutput {
                        candidates: &mut self.scratch.candidates.0,
                        resumes: &mut self.state.dag_resumes,
                        hits: &mut hits,
                    },
                )?;
                if self.input.is_profiled() == Flag::Raised
                    && let Some(new_headers) = hits.headers.get(hits_before..)
                    && !new_headers.is_empty()
                {
                    let now = self.prof_now();
                    self.input
                        .record_dag_direct_hits(new_headers, program, kidx, now);
                }
                let (mut match_acc_ns, mut sess, resumes_hits_start) =
                    (Nanos(0), PassNodeSession::Idle, hits.headers.len());
                for idx in 0..self.state.dag_resumes.len() {
                    let Some(&resume) = self.state.dag_resumes.get(idx) else {
                        continue;
                    };
                    let Some(clause) = program.body.clauses.get(resume.cid.0) else {
                        continue;
                    };
                    let Some(spec) = program.body.resume_specs.get(usize::from(resume.spec_id.0))
                    else {
                        return Err(WalkError::Library);
                    };
                    if spec.probe_once == Flag::Raised
                        && hits.headers.get(resumes_hits_start..).is_some_and(|t| {
                            lines::headers_contain_clause(t, resume.cid) == Flag::Raised
                        })
                    {
                        continue;
                    }
                    if sess == PassNodeSession::Idle {
                        self.state.clear_extra_anc();
                        self.matcher.begin_node(node, cache_mode);
                        sess = PassNodeSession::Begun;
                    }
                    self.input.on_clause_start(kidx, clause.rule, resume.cid);
                    let (before, cs) = (hits.headers.len(), self.prof_now());
                    let mut nstep = NodeStep {
                        source,
                        line_starts: &mut self.scratch.line_starts,
                        base_ancestors: &self.state.ancestors,
                        base_anc_counts: &self.scratch.anc_kind_counts,
                        extra_ancestors: &mut self.state.extra_anc,
                        line_tokens: &[],
                    };
                    self.matcher.match_root_resume(
                        &mut VmMatchTarget {
                            step: &mut nstep,
                            hits: &mut hits,
                        },
                        program,
                        &resume,
                        node,
                        facts,
                        clause,
                    )?;
                    match_acc_ns.0 += self
                        .input
                        .on_clause_end(
                            cs,
                            self.prof_now(),
                            kidx,
                            clause.rule,
                            resume.cid,
                            Count(hits.headers.len().saturating_sub(before)),
                        )
                        .0;
                }
                self.state.clear_dag_resumes();
                for idx in 0..self.scratch.candidates.0.len() {
                    let Some(&cid) = self.scratch.candidates.0.get(idx) else {
                        continue;
                    };
                    let Some(clause) = program.body.clauses.get(cid.0) else {
                        continue;
                    };
                    if post_walk::exclude_skips_node(
                        self.owner.screener.active_view(&self.scratch.screener),
                        self.phase,
                        facts.span,
                        clause,
                    ) == Flag::Raised
                    {
                        continue;
                    }
                    if sess == PassNodeSession::Idle {
                        self.state.clear_extra_anc();
                        self.matcher.begin_node(node, cache_mode);
                        sess = PassNodeSession::Begun;
                    }
                    self.input.on_clause_start(kidx, clause.rule, cid);
                    let (before, cs) = (hits.headers.len(), self.prof_now());
                    let mut nstep = NodeStep {
                        source,
                        line_starts: &mut self.scratch.line_starts,
                        base_ancestors: &self.state.ancestors,
                        base_anc_counts: &self.scratch.anc_kind_counts,
                        extra_ancestors: &mut self.state.extra_anc,
                        line_tokens: &[],
                    };
                    self.matcher.match_root(
                        &mut VmMatchTarget {
                            step: &mut nstep,
                            hits: &mut hits,
                        },
                        cid,
                        node,
                        facts,
                        clause,
                    )?;
                    match_acc_ns.0 += self
                        .input
                        .on_clause_end(
                            cs,
                            self.prof_now(),
                            kidx,
                            clause.rule,
                            cid,
                            Count(hits.headers.len().saturating_sub(before)),
                        )
                        .0;
                }
                self.scratch.clear_candidates();
                self.input
                    .on_node_loop_end(loop_started, self.prof_now(), kidx, match_acc_ns);
                Ok(())
            })();
            self.state.put_pass_hits(hits);
            res?;
        }
        if chk_t {
            let tok_started = self.prof_now();
            let active = self.owner.screener.active_view(&self.scratch.screener);
            {
                let mut tr = Tr::Session::from((
                    &self.owner.token_roots,
                    &mut self.scratch.token_roots,
                    self.tree,
                ));
                TokenRootsSessionServicePort::eval_node(
                    &mut tr,
                    active,
                    RootScanInput {
                        program,
                        source,
                        line_starts: &mut self.scratch.line_starts,
                        token_plan: self.state.token_plan,
                        node,
                        facts,
                        ancestors: &self.state.ancestors,
                    },
                    &mut self.scratch.token_hits,
                )?;
            }
            if !self.scratch.token_hits.0.is_empty() {
                let owner = AncestorFrame {
                    node,
                    kind: facts.kind,
                };
                self.state.clear_extra_anc();
                let mut hits = self.state.take_pass_hits();
                let res = (|| -> Result<(), WalkError> {
                    for idx in 0..self.scratch.token_hits.0.len() {
                        let Some(&hit) = self.scratch.token_hits.0.get(idx) else {
                            continue;
                        };
                        let Some(clause) = program.body.clauses.get(hit.cid.0) else {
                            continue;
                        };
                        self.input.on_clause_start(kidx, clause.rule, hit.cid);
                        let (before, hs) = (hits.headers.len(), self.prof_now());
                        let mut nstep = NodeStep {
                            source,
                            line_starts: &mut self.scratch.line_starts,
                            base_ancestors: &self.state.ancestors,
                            base_anc_counts: &self.scratch.anc_kind_counts,
                            extra_ancestors: &mut self.state.extra_anc,
                            line_tokens: &[],
                        };
                        self.matcher.match_token_root(
                            &mut VmMatchTarget {
                                step: &mut nstep,
                                hits: &mut hits,
                            },
                            hit.cid,
                            TokenRootAnchor {
                                owner,
                                token: hit.token,
                                field_index: hit.field_index,
                            },
                            clause,
                        )?;
                        self.input.record_clause_end(
                            hs,
                            self.prof_now(),
                            kidx,
                            clause.rule,
                            hit.cid,
                            Count(hits.headers.len().saturating_sub(before)),
                        );
                    }
                    Ok(())
                })();
                self.state.put_pass_hits(hits);
                res?;
            }
            self.input.on_tokens_end(tok_started, self.prof_now());
        }
        self.input.on_visit_leave(started, self.prof_now());
        Ok(())
    }

    fn execute_pass(
        &mut self,
        phase: WalkPhase,
        token_plan: TokenRootPlan,
        hits: &mut MatchedHits<T::Node>,
    ) -> Result<(), WalkError> {
        if self
            .owner
            .screener
            .active_view(&self.scratch.screener)
            .has_any_active_clauses
            == Flag::Lowered
        {
            return Ok(());
        }
        let need_preorder = self.setup_pass_state(phase, token_plan);
        let t_walk = self.prof_now();
        self.state.swap_pass_hits(hits);
        let tree = self.tree;
        let walk_res = if need_preorder == Flag::Raised {
            T::Preorder::from((tree, &mut *self)).run()
        } else {
            Ok(())
        };
        let outcome = walk_res.and_then(|()| self.run_post_preorder_roots(phase, token_plan));
        self.state.swap_pass_hits(hits);
        if outcome.is_ok() {
            self.input.on_total_walk_end(t_walk, self.prof_now());
        }
        outcome
    }
}

/// Rejected-file lexical walk session streaming syntax-independent clauses through `MatcherSession`.
pub(super) struct WalkPassLexicalService<'a, 'p, Owner: WalkPassServicePort, L, MS, F> {
    /// Immutable borrow of the stateless walk-pass service.
    owner: &'p Owner,
    /// Borrowed performance instrumentation recorder.
    instruments: &'p Owner::Kit,
    /// Mutable borrow of per-worker reusable pass scratch buffers.
    scratch: &'p mut PassScratch,
    /// Borrow of the rejected file's `LexicalFileServicePort`.
    lexical: &'p L,
    /// Active canonical structural matcher session bound to `lexical`.
    matcher: &'p mut MS,
    /// Per-pass program, source, and observer inputs.
    input: PassInput<'a, 'p>,
    /// Streaming chunk callback invoked on bounded lexical hit chunks and final remainder.
    on_chunk: F,
}

impl<'a, 'p, Owner: WalkPassServicePort, L, MS, F> WalkPassLexicalService<'a, 'p, Owner, L, MS, F> {
    /// Bind a rejected-file lexical walk session from `instruments` and `LexicalWalkBind`.
    pub(super) fn new<Kit: Instruments>(
        instruments: &'p Kit,
        bind: LexicalWalkBind<'a, 'p, Owner, L, MS, F>,
    ) -> Self
    where
        Owner: WalkPassServicePort<Kit = Kit>,
    {
        Self {
            owner: bind.owner,
            instruments,
            scratch: bind.scratch,
            lexical: bind.lexical,
            matcher: bind.matcher,
            input: bind.input,
            on_chunk: bind.on_chunk,
        }
    }
}

impl<'a, 'p, Owner: WalkPassServicePort, L, MS, F> From<LexicalWalkBind<'a, 'p, Owner, L, MS, F>>
    for WalkPassLexicalService<'a, 'p, Owner, L, MS, F>
{
    fn from(bind: LexicalWalkBind<'a, 'p, Owner, L, MS, F>) -> Self {
        Self::new(bind.owner.pass_kit(), bind)
    }
}

impl<
    Sc: ScreenerServicePort,
    Tr: TokenRootsServicePort,
    I: Instruments,
    L: LexicalFileServicePort,
    MS: MatcherLexicalSessionServicePort,
    F: FnMut(&mut MatchedHits<LexicalNoNode>) -> Result<(), WalkError>,
> TreeWalkServicePort for WalkPassLexicalService<'_, '_, WalkPassService<Sc, Tr, I>, L, MS, F>
{
    fn run(&mut self) -> Result<(), WalkError> {
        let start = self.instruments.enter(PointName::from(module_path!()));
        let outcome = (|| -> Result<(), WalkError> {
            let (program, source) = (self.input.program, self.input.source);
            TokenRootsServicePort::reset_file(
                &self.owner.token_roots,
                &mut self.scratch.token_roots,
            );
            self.scratch.reset_for_lexical_pass();
            let lex_plan = Sc::LexicalSession::from((
                &self.owner.screener,
                &mut self.scratch.screener,
                self.lexical,
            ))
            .prepare_lexical_tables(program, source);
            if self
                .owner
                .screener
                .active_view(&self.scratch.screener)
                .has_any_active_clauses
                == Flag::Lowered
            {
                return Ok(());
            }
            let t_walk = self.lex_prof_now();
            if lex_plan.has_flat_tokens == Flag::Raised {
                {
                    let active = self.owner.screener.active_view(&self.scratch.screener);
                    let mut tr_lex = Tr::LexicalSession::from((
                        &self.owner.token_roots,
                        &mut self.scratch.token_roots,
                        self.lexical,
                    ));
                    TokenRootsLexicalSessionServicePort::eval_flat(
                        &mut tr_lex,
                        active,
                        FlatTokenInput {
                            program,
                            source,
                            line_starts: &mut self.scratch.line_starts,
                            selection: lex_plan.flat_selection,
                        },
                        &mut self.scratch.token_hits,
                    )?;
                }
                for idx in 0..self.scratch.token_hits.0.len() {
                    let Some(&hit) = self.scratch.token_hits.0.get(idx) else {
                        continue;
                    };
                    let Some(clause) = program.body.clauses.get(hit.cid.0) else {
                        continue;
                    };
                    if local_helpers::is_rule_syntax_independent(program, clause.rule)
                        == Flag::Lowered
                    {
                        continue;
                    }
                    self.scratch.clear_lexical_extra_anc();
                    let mut hits = self.scratch.take_lexical_hits();
                    let mut step = NodeStep {
                        source,
                        line_starts: &mut self.scratch.line_starts,
                        base_ancestors: &[],
                        base_anc_counts: &[],
                        extra_ancestors: &mut self.scratch.lexical_extra_anc,
                        line_tokens: &[],
                    };
                    let res = self.matcher.match_lexical_token_root(
                        &mut VmMatchTarget {
                            step: &mut step,
                            hits: &mut hits,
                        },
                        hit.cid,
                        TokenRootAnchor {
                            owner: post_walk::LEXICAL_OWNER,
                            token: hit.token,
                            field_index: hit.field_index,
                        },
                        clause,
                    );
                    self.scratch.put_lexical_hits(hits);
                    res?;
                    self.maybe_flush_hits()?;
                }
            }
            self.run_lexical_direct_tokens(lex_plan)?;
            if !program.body.file_clauses.is_empty() {
                let root_facts = post_walk::lexical_root_facts(source)?;
                for &cid in &program.body.file_clauses {
                    let active = self.owner.screener.active_view(&self.scratch.screener);
                    if post_walk::clause_bit_set(active.admitted_bits, cid) == Flag::Raised
                        && let Some(clause) = program.body.clauses.get(cid.0)
                        && local_helpers::is_rule_syntax_independent(program, clause.rule)
                            == Flag::Raised
                    {
                        self.scratch.clear_lexical_extra_anc();
                        let mut hits = self.scratch.take_lexical_hits();
                        let mut step = NodeStep {
                            source,
                            line_starts: &mut self.scratch.line_starts,
                            base_ancestors: &[],
                            base_anc_counts: &[],
                            extra_ancestors: &mut self.scratch.lexical_extra_anc,
                            line_tokens: &[],
                        };
                        let res = self.matcher.match_lexical_root(
                            &mut VmMatchTarget {
                                step: &mut step,
                                hits: &mut hits,
                            },
                            cid,
                            root_facts,
                            clause,
                        );
                        self.scratch.put_lexical_hits(hits);
                        res?;
                        self.maybe_flush_hits()?;
                    }
                }
            }
            self.run_lexical_lines_and_flush(t_walk)
        })();
        self.instruments.leave(start, &[]);
        outcome
    }
}

#[cfg(test)]
pub(super) fn assert_spatial_set_cache_dedup() {
    guards::assert_spatial_set_cache_dedup();
}
