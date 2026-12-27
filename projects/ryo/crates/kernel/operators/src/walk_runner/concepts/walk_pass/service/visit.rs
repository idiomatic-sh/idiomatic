//! Monomorphized quiet vs profiled `visit_active` handler for `WalkPassReader`.

mod observer;

use self::observer::{ProfiledPassObserver, QuietPassObserver, WalkPassObserver};
use super::{
    PassClock, PassNodeSession, WalkPassReader, WalkPassService, slice_span,
    span_contains_any_rule_hit, trie_is_empty,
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
use crate::direct_match::concepts::trie_dispatch::interface::{
    TrieDispatchInput, TrieDispatchSessionServicePort,
};
use crate::direct_match::concepts::vm_ir::schema::{TRIE_EMPTY, TrieId};
use crate::direct_match::schema::{DirectProgram, KindFlagBits, SourceBytes};
use crate::direct_walk::schema::AncestorFrame;
use crate::walk_runner::types::{ActiveDispatch, WalkPhase};
use instrumentation::Instruments;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_tree::interface::SyntaxTreeServicePort;
use ryo_language::walk::concepts::syntax_tree::schema::NodeFacts;
use ryo_language::{Count, Flag};
use std::marker::PhantomData;
use std::mem;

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
struct ActiveNodeVisitor<'a, 'p, 'r, O, Sc, Tr, I, T: SyntaxTreeServicePort, MS, TDS> {
    /// Mutable borrow of the active walk-pass reader.
    reader: &'r mut WalkPassReader<'a, 'p, WalkPassService<Sc, Tr, I>, T, MS, TDS>,
    /// Immutable node metadata for this visit.
    ctx: ActiveNodeCtx<T::Node>,
    /// Source slice covering `ctx.facts.span`.
    nbytes: SourceBytes<'a>,
    /// Active per-node matcher timing clock.
    matcher_clock: PassClock,
    /// Phantom marker pinning the static `WalkPassObserver` type.
    observer: PhantomData<O>,
}

impl<O, Sc, Tr, I, T, MS, TDS> ActiveNodeVisitor<'_, '_, '_, O, Sc, Tr, I, T, MS, TDS>
where
    O: WalkPassObserver,
    Sc: ScreenerServicePort,
    Tr: TokenRootsServicePort,
    I: Instruments,
    T: SyntaxTreeServicePort,
    MS: MatcherSessionServicePort<T::Node>,
    TDS: TrieDispatchSessionServicePort<T::Node>,
{
    /// Execute active AST and token-root matching for one visited node under observer `O`.
    #[inline]
    fn visit(
        reader: &mut WalkPassReader<'_, '_, WalkPassService<Sc, Tr, I>, T, MS, TDS>,
        node: T::Node,
        facts: NodeFacts,
        kidx: Count,
        kf: KindFlagBits,
        dispatch: ActiveDispatch,
    ) -> Result<(), WalkError> {
        let (started, matcher_clock) = O::on_visit_enter(reader, kidx);
        let has_n = matches!(dispatch, ActiveDispatch::NodeOnly | ActiveDispatch::Both);
        let chk_t = matches!(dispatch, ActiveDispatch::TokenOnly | ActiveDispatch::Both);
        let trie_id = if has_n {
            root_trie_id(reader.input.program, reader.phase, kidx)
        } else {
            TRIE_EMPTY
        };
        let run_n = trie_is_empty(trie_id) == Flag::Lowered;
        let final_clock = if run_n || chk_t {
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
                matcher_clock,
                observer: PhantomData::<O>,
            };
            if run_n {
                visitor.visit_nodes(trie_id)?;
            }
            if chk_t {
                visitor.visit_tokens()?;
            }
            visitor.matcher_clock
        } else {
            matcher_clock
        };
        O::on_visit_leave(reader, started, final_clock);
        Ok(())
    }

    /// Execute trie dispatch and root matching for AST node-root clauses on a live `trie_id`.
    #[inline]
    fn visit_nodes(&mut self, trie_id: TrieId) -> Result<(), WalkError> {
        let program = self.reader.input.program;
        let source = self.reader.input.source;
        let started = O::on_node_loop_start(self.reader);
        let mut match_acc_ns = 0_u64;
        {
            let active = self.reader.owner.screener.active_view();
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
                &mut self.reader.owner.candidates,
            )?;
        }
        let total = self.reader.owner.candidates.len();
        if total > 0 {
            let mut session_state = PassNodeSession::Idle;
            for idx in 0..total {
                let Some(&cid) = self.reader.owner.candidates.get(idx) else {
                    continue;
                };
                let Some(clause) = program.body.clauses.get(cid.0) else {
                    continue;
                };
                if matches!(self.reader.phase, WalkPhase::Exclude)
                    && clause.exclude_in_root == Flag::Raised
                {
                    let active = self.reader.owner.screener.active_view();
                    if active.has_exclude_rule_hits == Flag::Raised
                        && span_contains_any_rule_hit(
                            self.ctx.facts.span,
                            clause.rule,
                            active.exclude_rule_hits,
                        ) == Flag::Lowered
                    {
                        continue;
                    }
                }
                if session_state == PassNodeSession::Idle {
                    if !self.reader.extra_anc.is_empty() {
                        self.reader.extra_anc.clear();
                        if self.reader.extra_anc.capacity() > EXTRA_ANC_RETAIN_CAP {
                            self.reader.extra_anc.shrink_to(EXTRA_ANC_RETAIN_CAP);
                        }
                    }
                    self.reader
                        .matcher
                        .begin_node(self.ctx.node, self.ctx.cache_mode);
                    session_state = PassNodeSession::Begun;
                }
                let (before_hits, clause_started) =
                    O::on_clause_start(self.reader, self.ctx.kidx, clause.rule, cid);
                let mut nstep = NodeStep {
                    source,
                    line_starts: &mut self.reader.owner.line_starts,
                    base_ancestors: &self.reader.ancestors,
                    base_anc_counts: &self.reader.owner.anc_kind_counts,
                    extra_ancestors: &mut self.reader.extra_anc,
                    line_tokens: &[],
                    timing: O::matcher_timing(&mut self.matcher_clock),
                };
                let mut target = MatchTarget {
                    step: &mut nstep,
                    hits: &mut self.reader.hits,
                };
                self.reader.matcher.match_root(
                    &mut target,
                    cid,
                    self.ctx.node,
                    self.ctx.facts,
                    clause,
                )?;
                match_acc_ns += O::on_clause_end(
                    self.reader,
                    before_hits,
                    clause_started,
                    self.ctx.kidx,
                    clause.rule,
                    cid,
                );
            }
            self.reader.owner.candidates.clear();
            if self.reader.owner.candidates.capacity() > CANDIDATES_RETAIN_CAP {
                self.reader
                    .owner
                    .candidates
                    .shrink_to(CANDIDATES_RETAIN_CAP);
            }
        }
        O::on_node_loop_end(self.reader, started, self.ctx.kidx, match_acc_ns);
        Ok(())
    }

    /// Execute AST-owned token-root evaluation and matching on `self.ctx.node`.
    #[inline]
    fn visit_tokens(&mut self) -> Result<(), WalkError> {
        let program = self.reader.input.program;
        let source = self.reader.input.source;
        let (started, mut tok_clock) = O::on_tokens_start(self.reader);
        let owner = AncestorFrame {
            node: self.ctx.node,
            kind: self.ctx.facts.kind,
        };
        {
            let active = self.reader.owner.screener.active_view();
            let mut tr = Tr::Session::from((&mut self.reader.owner.token_roots, self.reader.tree));
            tr.eval_node(
                active,
                TokenRootInput {
                    program,
                    source,
                    line_starts: &mut self.reader.owner.line_starts,
                    token_plan: self.reader.token_plan,
                    node: self.ctx.node,
                    facts: self.ctx.facts,
                    ancestors: &self.reader.ancestors,
                    nbytes: self.nbytes,
                },
                &mut self.reader.owner.token_hits,
            )?;
        }
        let total = self.reader.owner.token_hits.len();
        if total > 0 {
            if !self.reader.extra_anc.is_empty() {
                self.reader.extra_anc.clear();
                if self.reader.extra_anc.capacity() > EXTRA_ANC_RETAIN_CAP {
                    self.reader.extra_anc.shrink_to(EXTRA_ANC_RETAIN_CAP);
                }
            }
            for idx in 0..total {
                let Some(&hit) = self.reader.owner.token_hits.get(idx) else {
                    continue;
                };
                let Some(clause) = program.body.clauses.get(hit.cid.0) else {
                    continue;
                };
                let (before_hits, hit_started) =
                    O::on_token_hit_start(self.reader, self.ctx.kidx, clause.rule, hit.cid);
                let mut nstep = NodeStep {
                    source,
                    line_starts: &mut self.reader.owner.line_starts,
                    base_ancestors: &self.reader.ancestors,
                    base_anc_counts: &self.reader.owner.anc_kind_counts,
                    extra_ancestors: &mut self.reader.extra_anc,
                    line_tokens: &[],
                    timing: O::matcher_timing(&mut tok_clock),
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
                O::on_token_hit_end(
                    self.reader,
                    before_hits,
                    hit_started,
                    self.ctx.kidx,
                    clause.rule,
                    hit.cid,
                );
            }
        }
        let prev_clock = mem::replace(&mut self.matcher_clock, PassClock::Unobserved);
        self.matcher_clock = O::on_tokens_end(self.reader, started, tok_clock, prev_clock);
        Ok(())
    }
}

/// Dispatch an active node on the unprofiled hot path.
#[inline]
pub(super) fn visit_active_quiet<Sc, Tr, I, T, MS, TDS>(
    reader: &mut WalkPassReader<'_, '_, WalkPassService<Sc, Tr, I>, T, MS, TDS>,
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
    MS: MatcherSessionServicePort<T::Node>,
    TDS: TrieDispatchSessionServicePort<T::Node>,
{
    ActiveNodeVisitor::<QuietPassObserver, _, _, _, _, _, _>::visit(
        reader, node, facts, kidx, kf, dispatch,
    )
}

/// Dispatch an active node with full per-kind and per-clause timing instrumentation.
#[cold]
#[inline(never)]
pub(super) fn visit_active_profiled<Sc, Tr, I, T, MS, TDS>(
    reader: &mut WalkPassReader<'_, '_, WalkPassService<Sc, Tr, I>, T, MS, TDS>,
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
    MS: MatcherSessionServicePort<T::Node>,
    TDS: TrieDispatchSessionServicePort<T::Node>,
{
    ActiveNodeVisitor::<ProfiledPassObserver, _, _, _, _, _, _>::visit(
        reader, node, facts, kidx, kf, dispatch,
    )
}
