//! Monomorphized active-node dispatch handler for `WalkPassReader` using zero-cost `ExecutionObserver`.

use super::lines::span_contains_any_rule_hit;
use super::{WalkPassReader, WalkPassService, slice_span, trie_is_empty};
use crate::direct_match::concepts::matcher::interface::MatcherSessionServicePort;
use crate::direct_match::concepts::matcher::types::{
    MatchTarget, NodeStep, RootTokenCache, TokenRootAnchor,
};
use crate::direct_match::concepts::screener::constants::KF_CACHE_TOKS;
use crate::direct_match::concepts::screener::interface::ScreenerServicePort;
use crate::direct_match::concepts::token_roots::interface::{
    TokenRootInput, TokenRootsServicePort, TokenRootsSessionServicePort as _,
};
use crate::direct_match::concepts::trie_dispatch::interface::{
    TrieDispatchInput, TrieDispatchSessionServicePort,
};
use crate::direct_match::concepts::vm_ir::schema::{TRIE_EMPTY, TrieId};
use crate::direct_match::schema::{DirectProgram, ExecutionObserver, KindFlagBits, SourceBytes};
use crate::direct_walk::schema::AncestorFrame;
use crate::walk_runner::concepts::walk_pass::types::PassNodeSession;
use crate::walk_runner::types::{ActiveDispatch, WalkPhase};
use instrumentation::Instruments;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_tree::interface::SyntaxTreeServicePort;
use ryo_language::walk::concepts::syntax_tree::schema::NodeFacts;
use ryo_language::{Count, Flag};

/// Maximum retained capacity for reusable extra-ancestor scratch across nodes.
const EXTRA_ANC_RETAIN_CAP: usize = 64;
/// Maximum retained capacity for reusable candidate-clause scratch across nodes.
const CANDIDATES_RETAIN_CAP: usize = 64;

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

/// Return the root `TrieId` for `kidx` when present in `kind_tries`, else `TRIE_EMPTY`.
#[inline]
fn root_trie_id(program: &DirectProgram, phase: WalkPhase, kidx: Count) -> TrieId {
    let kind_tries = match phase {
        WalkPhase::Emit => &program.body.kind_tries,
        WalkPhase::Exclude => &program.body.exclude_kind_tries,
    };
    match kind_tries.get(kidx.0) {
        Some(&id) => id,
        None => TRIE_EMPTY,
    }
}

/// Co-mutated active-node visitor executing node-root and token-root matching under observer `O`.
struct ActiveNodeVisitor<'a, 'p, 'r, Sc, Tr, I, T: SyntaxTreeServicePort, O, MS, TDS> {
    /// Mutable borrow of the active walk-pass reader.
    reader: &'r mut WalkPassReader<'a, 'p, WalkPassService<Sc, Tr, I>, T, O, MS, TDS>,
    /// Immutable node metadata for this visit.
    ctx: ActiveNodeCtx<T::Node>,
    /// Source slice covering `ctx.facts.span`.
    nbytes: SourceBytes<'a>,
}

impl<Sc, Tr, I, T, O, MS, TDS> ActiveNodeVisitor<'_, '_, '_, Sc, Tr, I, T, O, MS, TDS>
where
    Sc: ScreenerServicePort,
    Tr: TokenRootsServicePort,
    I: Instruments,
    T: SyntaxTreeServicePort,
    O: ExecutionObserver,
    MS: MatcherSessionServicePort<T::Node, O::MatcherObs>,
    TDS: TrieDispatchSessionServicePort<T::Node>,
{
    /// Run one candidate node-root clause on `self.ctx.node`, lazily initializing the node session.
    #[inline]
    fn match_candidate_clause(
        &mut self,
        cid: crate::direct_match::schema::ClauseId,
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
        if *session_state == PassNodeSession::Idle {
            if !self.reader.extra_anc.is_empty() {
                self.reader.extra_anc.clear();
                if self.reader.extra_anc.capacity() > EXTRA_ANC_RETAIN_CAP {
                    self.reader.extra_anc.shrink_to(EXTRA_ANC_RETAIN_CAP);
                }
            }
            self.reader
                .matcher
                .begin_node(self.ctx.node, self.ctx.cache_mode);
            *session_state = PassNodeSession::Begun;
        }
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

    /// Execute trie dispatch and root matching for AST node-root clauses on a live `trie_id`.
    #[inline]
    fn visit_nodes(&mut self, trie_id: TrieId) -> Result<(), WalkError> {
        let program = self.reader.input.program;
        let source = self.reader.input.source;
        let started = self
            .reader
            .input
            .observer
            .stamp(|| self.reader.owner.instruments.now_ns());
        let mut match_acc_ns = 0_u64;
        {
            let active = self
                .reader
                .owner
                .screener
                .active_view(&self.reader.scratch.screener);
            self.reader.trie_dispatch.dispatch(
                active,
                TrieDispatchInput {
                    program,
                    source,
                    ancestors: &self.reader.ancestors,
                    root: self.ctx.node,
                    root_facts: self.ctx.facts,
                    nbytes: self.nbytes,
                    trie_id,
                },
                &mut self.reader.scratch.candidates,
            )?;
        }
        let total = self.reader.scratch.candidates.len();
        if total > 0 {
            let mut session_state = PassNodeSession::Idle;
            for idx in 0..total {
                let Some(&cid) = self.reader.scratch.candidates.get(idx) else {
                    continue;
                };
                match_acc_ns += self.match_candidate_clause(cid, &mut session_state)?;
            }
            self.reader.scratch.candidates.clear();
            if self.reader.scratch.candidates.capacity() > CANDIDATES_RETAIN_CAP {
                self.reader
                    .scratch
                    .candidates
                    .shrink_to(CANDIDATES_RETAIN_CAP);
            }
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
                    nbytes: self.nbytes,
                },
                &mut self.reader.scratch.token_hits,
            )?;
        }
        let total = self.reader.scratch.token_hits.len();
        if total > 0 {
            if !self.reader.extra_anc.is_empty() {
                self.reader.extra_anc.clear();
                if self.reader.extra_anc.capacity() > EXTRA_ANC_RETAIN_CAP {
                    self.reader.extra_anc.shrink_to(EXTRA_ANC_RETAIN_CAP);
                }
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
    MS: MatcherSessionServicePort<T::Node, O::MatcherObs>,
    TDS: TrieDispatchSessionServicePort<T::Node>,
{
    let started = reader
        .input
        .observer
        .on_visit_enter(kidx, || reader.owner.instruments.now_ns());
    let has_n = matches!(dispatch, ActiveDispatch::NodeOnly | ActiveDispatch::Both);
    let chk_t = matches!(dispatch, ActiveDispatch::TokenOnly | ActiveDispatch::Both);
    let trie_id = if has_n {
        root_trie_id(reader.input.program, reader.phase, kidx)
    } else {
        TRIE_EMPTY
    };
    let run_n = trie_is_empty(trie_id) == Flag::Lowered;
    if run_n || chk_t {
        let nbytes = slice_span(reader.input.source, facts.span)?;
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
            nbytes,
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
