//! Monomorphized active-node dispatch handler for `WalkPassReader` using zero-cost `ExecutionObserver`.

use super::lines::span_contains_any_rule_hit;
use super::{WalkPassReader, WalkPassService, slice_span};
use crate::direct_match::concepts::decision_dag::interface::{
    DagResumeHit, DecisionDagInput, DecisionDagOutput, DecisionDagSessionServicePort,
};
use crate::direct_match::concepts::matcher::interface::MatcherSessionServicePort;
use crate::direct_match::concepts::matcher::types::{
    MatchTarget, NodeStep, RootTokenCache, TokenRootAnchor,
};
use crate::direct_match::concepts::screener::constants::KF_CACHE_TOKS;
use crate::direct_match::concepts::screener::interface::ScreenerServicePort;
use crate::direct_match::concepts::token_roots::interface::{
    TokenRootInput, TokenRootsServicePort, TokenRootsSessionServicePort as _,
};
use crate::direct_match::concepts::vm_ir::schema::{TRIE_EMPTY, TrieId};
use crate::direct_match::concepts::vm_ir::trie::eval::trie_is_empty;
use crate::direct_match::schema::{ClauseId, ExecutionObserver, KindFlagBits, SourceBytes};
use crate::direct_walk::schema::AncestorFrame;
use crate::walk_runner::concepts::walk_pass::types::PassNodeSession;
use crate::walk_runner::types::{ActiveDispatch, WalkPhase};
use instrumentation::Instruments;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_tree::interface::SyntaxTreeServicePort;
use ryo_language::walk::concepts::syntax_tree::schema::NodeFacts;
use ryo_language::{Count, Flag};

/// Clear a reusable per-node scratch buffer without shrinking during a file walk
/// (capacities are bounded once per pass in `reset_pass_scratch` / `execute_pass`).
#[inline]
fn clear_warm_vec<T>(vec: &mut Vec<T>) {
    vec.clear();
}

/// Lazily sliced source bytes covering the active node's span.
#[derive(Clone, Copy)]
enum LazyBytes<'a> {
    /// Span has not yet been sliced out of `source`.
    Unloaded,
    /// Span has been validated and sliced.
    Loaded(SourceBytes<'a>),
}

/// Bundled immutable node parameters for candidate clause matching.
struct ActiveNodeCtx<Node> {
    /// Current visited syntax node.
    node: Node,
    /// Cached facts for `node`.
    facts: NodeFacts,
    /// Numeric syntax-kind index.
    kidx: Count,
    /// Root token caching policy for `node`.
    cache_mode: RootTokenCache,
}

/// Co-mutated active-node visitor executing node-root and token-root matching under observer `O`.
struct ActiveNodeVisitor<'a, 'p, 'r, Sc, Tr, I, T: SyntaxTreeServicePort, O, MS, TDS> {
    /// Mutable borrow of the active walk-pass reader.
    reader: &'r mut WalkPassReader<'a, 'p, WalkPassService<Sc, Tr, I>, T, O, MS, TDS>,
    /// Immutable node metadata for this visit.
    ctx: ActiveNodeCtx<T::Node>,
    /// Lazily sliced source bytes covering `ctx.facts.span`.
    nbytes: LazyBytes<'a>,
}

impl<'a, Sc, Tr, I, T, O, MS, TDS> ActiveNodeVisitor<'a, '_, '_, Sc, Tr, I, T, O, MS, TDS>
where
    Sc: ScreenerServicePort,
    Tr: TokenRootsServicePort,
    I: Instruments,
    T: SyntaxTreeServicePort,
    O: ExecutionObserver,
    MS: MatcherSessionServicePort<T::Node>,
    TDS: DecisionDagSessionServicePort<T::Node>,
{
    /// Lazily validate and slice `ctx.facts.span` out of `source` at most once per active node.
    #[inline]
    fn ensure_nbytes(&mut self) -> Result<SourceBytes<'a>, WalkError> {
        match self.nbytes {
            LazyBytes::Loaded(bytes) => Ok(bytes),
            LazyBytes::Unloaded => {
                let bytes = slice_span(self.reader.input.source, self.ctx.facts.span)?;
                self.nbytes = LazyBytes::Loaded(bytes);
                Ok(bytes)
            }
        }
    }

    /// Lazily begin the per-node matcher session once before any resume or candidate VM execution.
    #[inline]
    fn ensure_matcher_session(&mut self, session_state: &mut PassNodeSession) {
        if *session_state == PassNodeSession::Idle {
            if !self.reader.extra_anc.is_empty() {
                clear_warm_vec(&mut self.reader.extra_anc);
            }
            self.reader
                .matcher
                .begin_node(self.ctx.node, self.ctx.cache_mode);
            *session_state = PassNodeSession::Begun;
        }
    }

    /// Run one prefix-proven `DagResumeHit` on `self.ctx.node` starting at `resume_pc`.
    #[inline]
    fn match_resume_hit(
        &mut self,
        resume: &DagResumeHit<T::Node>,
        resumes_hits_start: usize,
        session_state: &mut PassNodeSession,
    ) -> Result<u64, WalkError> {
        let program = self.reader.input.program;
        let source = self.reader.input.source;
        let Some(clause) = program.body.clauses.get(resume.cid.0) else {
            return Ok(0);
        };
        let Some(spec) = program.body.resume_specs.get(usize::from(resume.spec_id)) else {
            return Err(WalkError::Library);
        };
        if spec.probe_once == Flag::Raised
            && self
                .reader
                .hits
                .headers()
                .get(resumes_hits_start..)
                .is_some_and(|hs| hs.iter().any(|hdr| hdr.clause == resume.cid))
        {
            return Ok(0);
        }
        self.ensure_matcher_session(session_state);
        let before_hits = self.reader.hits.len();
        let clause_started = self.reader.input.observer.on_clause_start(
            self.ctx.kidx,
            clause.rule,
            resume.cid,
            || self.reader.owner.instruments.now_ns(),
        );
        let mut nstep = NodeStep {
            source,
            line_starts: &mut self.reader.scratch.line_starts,
            base_ancestors: &self.reader.ancestors,
            base_anc_counts: &self.reader.scratch.anc_kind_counts,
            extra_ancestors: &mut self.reader.extra_anc,
            line_tokens: &[],
        };
        let mut target = MatchTarget {
            step: &mut nstep,
            hits: &mut self.reader.hits,
        };
        self.reader.matcher.match_root_resume(
            &mut target,
            program,
            resume,
            self.ctx.node,
            self.ctx.facts,
            clause,
        )?;
        let added = Count(self.reader.hits.len().saturating_sub(before_hits));
        Ok(self.reader.input.observer.on_clause_end(
            clause_started,
            self.ctx.kidx,
            clause.rule,
            resume.cid,
            added,
            || self.reader.owner.instruments.now_ns(),
        ))
    }

    /// Run one full-VM candidate node-root clause on `self.ctx.node`, lazily initializing the node session.
    #[inline]
    fn match_candidate_clause(
        &mut self,
        cid: ClauseId,
        session_state: &mut PassNodeSession,
    ) -> Result<u64, WalkError> {
        let program = self.reader.input.program;
        let source = self.reader.input.source;
        let Some(clause) = program.body.clauses.get(cid.0) else {
            return Ok(0);
        };
        if matches!(self.reader.phase, WalkPhase::Exclude) && clause.exclude_in_root == Flag::Raised
        {
            let active = self
                .reader
                .owner
                .screener
                .active_view(&self.reader.scratch.screener);
            if active.has_exclude_rule_hits == Flag::Raised
                && span_contains_any_rule_hit(
                    self.ctx.facts.span,
                    clause.rule,
                    active.exclude_rule_hits,
                ) == Flag::Lowered
            {
                return Ok(0);
            }
        }
        self.ensure_matcher_session(session_state);
        let before_hits = self.reader.hits.len();
        let clause_started =
            self.reader
                .input
                .observer
                .on_clause_start(self.ctx.kidx, clause.rule, cid, || {
                    self.reader.owner.instruments.now_ns()
                });
        let mut nstep = NodeStep {
            source,
            line_starts: &mut self.reader.scratch.line_starts,
            base_ancestors: &self.reader.ancestors,
            base_anc_counts: &self.reader.scratch.anc_kind_counts,
            extra_ancestors: &mut self.reader.extra_anc,
            line_tokens: &[],
        };
        let mut target = MatchTarget {
            step: &mut nstep,
            hits: &mut self.reader.hits,
        };
        self.reader
            .matcher
            .match_root(&mut target, cid, self.ctx.node, self.ctx.facts, clause)?;
        let added = Count(self.reader.hits.len().saturating_sub(before_hits));
        Ok(self.reader.input.observer.on_clause_end(
            clause_started,
            self.ctx.kidx,
            clause.rule,
            cid,
            added,
            || self.reader.owner.instruments.now_ns(),
        ))
    }

    /// Execute fused register-carrying decision-DAG dispatch, direct hits, resumes, and tail candidates.
    #[inline]
    fn visit_nodes(&mut self, trie_id: TrieId) -> Result<(), WalkError> {
        let started = self
            .reader
            .input
            .observer
            .stamp(|| self.reader.owner.instruments.now_ns());
        let program = self.reader.input.program;
        let source = self.reader.input.source;
        let nbytes = self.ensure_nbytes()?;
        let hits_before = self.reader.hits.len();
        {
            let active = self
                .reader
                .owner
                .screener
                .active_view(&self.reader.scratch.screener);
            let input = DecisionDagInput {
                program,
                source,
                ancestors: &self.reader.ancestors,
                root: self.ctx.node,
                root_facts: self.ctx.facts,
                nbytes,
                trie_id,
                active_guards: self.reader.active_guards,
            };
            self.reader.decision_dag.dispatch(
                active,
                input,
                DecisionDagOutput {
                    candidates: &mut self.reader.scratch.candidates,
                    resumes: &mut self.reader.dag_resumes,
                    hits: &mut self.reader.hits,
                },
            )?;
        }
        if O::PROFILED == Flag::Raised && self.reader.hits.len() > hits_before {
            for idx in hits_before..self.reader.hits.len() {
                if let Some(hdr) = self.reader.hits.headers().get(idx)
                    && let Some(clause) = program.body.clauses.get(hdr.clause.0)
                {
                    let stamp = self.reader.input.observer.on_clause_start(
                        self.ctx.kidx,
                        clause.rule,
                        hdr.clause,
                        || self.reader.owner.instruments.now_ns(),
                    );
                    let _elapsed = self.reader.input.observer.on_clause_end(
                        stamp,
                        self.ctx.kidx,
                        clause.rule,
                        hdr.clause,
                        Count(1),
                        || self.reader.owner.instruments.now_ns(),
                    );
                }
            }
        }
        let mut match_acc_ns = 0_u64;
        let mut session_state = PassNodeSession::Idle;
        let resume_total = self.reader.dag_resumes.len();
        if resume_total > 0 {
            let resumes_hits_start = self.reader.hits.len();
            for idx in 0..resume_total {
                let Some(&resume) = self.reader.dag_resumes.get(idx) else {
                    continue;
                };
                match_acc_ns +=
                    self.match_resume_hit(&resume, resumes_hits_start, &mut session_state)?;
            }
            clear_warm_vec(&mut self.reader.dag_resumes);
        }
        let cand_total = self.reader.scratch.candidates.len();
        if cand_total > 0 {
            for idx in 0..cand_total {
                let Some(&cid) = self.reader.scratch.candidates.get(idx) else {
                    continue;
                };
                match_acc_ns += self.match_candidate_clause(cid, &mut session_state)?;
            }
            clear_warm_vec(&mut self.reader.scratch.candidates);
        }
        self.reader
            .input
            .observer
            .on_node_loop_end(started, self.ctx.kidx, match_acc_ns, || {
                self.reader.owner.instruments.now_ns()
            });
        Ok(())
    }

    /// Execute AST-owned token-root evaluation and matching on `self.ctx.node`.
    #[inline]
    fn visit_tokens(&mut self) -> Result<(), WalkError> {
        let program = self.reader.input.program;
        let source = self.reader.input.source;
        let nbytes = self.ensure_nbytes()?;
        let started = self
            .reader
            .input
            .observer
            .stamp(|| self.reader.owner.instruments.now_ns());
        let owner = AncestorFrame {
            node: self.ctx.node,
            kind: self.ctx.facts.kind,
        };
        {
            let active = self
                .reader
                .owner
                .screener
                .active_view(&self.reader.scratch.screener);
            let mut tr = Tr::Session::from((
                &self.reader.owner.token_roots,
                &mut self.reader.scratch.token_roots,
                self.reader.tree,
            ));
            tr.eval_node(
                active,
                TokenRootInput {
                    program,
                    source,
                    line_starts: &mut self.reader.scratch.line_starts,
                    token_plan: self.reader.token_plan,
                    node: self.ctx.node,
                    facts: self.ctx.facts,
                    ancestors: &self.reader.ancestors,
                    nbytes,
                },
                &mut self.reader.scratch.token_hits,
            )?;
        }
        let total = self.reader.scratch.token_hits.len();
        if total > 0 {
            if !self.reader.extra_anc.is_empty() {
                clear_warm_vec(&mut self.reader.extra_anc);
            }
            for idx in 0..total {
                let Some(&hit) = self.reader.scratch.token_hits.get(idx) else {
                    continue;
                };
                let Some(clause) = program.body.clauses.get(hit.cid.0) else {
                    continue;
                };
                let before_hits = self.reader.hits.len();
                let hit_started = self.reader.input.observer.on_token_hit_start(
                    self.ctx.kidx,
                    clause.rule,
                    hit.cid,
                    || self.reader.owner.instruments.now_ns(),
                );
                let mut nstep = NodeStep {
                    source,
                    line_starts: &mut self.reader.scratch.line_starts,
                    base_ancestors: &self.reader.ancestors,
                    base_anc_counts: &self.reader.scratch.anc_kind_counts,
                    extra_ancestors: &mut self.reader.extra_anc,
                    line_tokens: &[],
                };
                let mut target = MatchTarget {
                    step: &mut nstep,
                    hits: &mut self.reader.hits,
                };
                self.reader.matcher.match_token_root(
                    &mut target,
                    hit.cid,
                    TokenRootAnchor {
                        owner,
                        token: hit.token,
                        field_index: hit.field_index,
                    },
                    clause,
                )?;
                let added = Count(self.reader.hits.len().saturating_sub(before_hits));
                self.reader.input.observer.on_token_hit_end(
                    hit_started,
                    self.ctx.kidx,
                    clause.rule,
                    hit.cid,
                    added,
                    || self.reader.owner.instruments.now_ns(),
                );
            }
        }
        self.reader
            .input
            .observer
            .on_tokens_end(started, || self.reader.owner.instruments.now_ns());
        Ok(())
    }
}

/// Dispatch an active node using the statically monomorphized `ExecutionObserver`.
#[inline]
pub(super) fn visit_active<Sc, Tr, I, T, O, MS, TDS>(
    reader: &mut WalkPassReader<'_, '_, WalkPassService<Sc, Tr, I>, T, O, MS, TDS>,
    node: T::Node,
    facts: NodeFacts,
    kidx: Count,
    kf: KindFlagBits,
    dispatch: ActiveDispatch,
) -> Result<(), WalkError>
where
    Sc: ScreenerServicePort,
    Tr: TokenRootsServicePort,
    I: Instruments,
    T: SyntaxTreeServicePort,
    O: ExecutionObserver,
    MS: MatcherSessionServicePort<T::Node>,
    TDS: DecisionDagSessionServicePort<T::Node>,
{
    let started = reader
        .input
        .observer
        .on_visit_enter(kidx, || reader.owner.instruments.now_ns());
    let has_n = matches!(dispatch, ActiveDispatch::NodeOnly | ActiveDispatch::Both);
    let chk_t = matches!(dispatch, ActiveDispatch::TokenOnly | ActiveDispatch::Both);
    let trie_id = if has_n {
        let active = reader.owner.screener.active_view(&reader.scratch.screener);
        active
            .effective_kind_trie
            .get(kidx.0)
            .copied()
            .unwrap_or(TRIE_EMPTY)
    } else {
        TRIE_EMPTY
    };
    let run_n = trie_is_empty(trie_id) == Flag::Lowered;
    if run_n || chk_t {
        let mut visitor = ActiveNodeVisitor {
            reader,
            ctx: ActiveNodeCtx {
                node,
                facts,
                kidx,
                cache_mode: if (kf.0 & KF_CACHE_TOKS) != 0 {
                    RootTokenCache::Cache
                } else {
                    RootTokenCache::Direct
                },
            },
            nbytes: LazyBytes::Unloaded,
        };
        if run_n {
            visitor.visit_nodes(trie_id)?;
        }
        if chk_t {
            visitor.visit_tokens()?;
        }
    }
    reader
        .input
        .observer
        .on_visit_leave(started, || reader.owner.instruments.now_ns());
    Ok(())
}
