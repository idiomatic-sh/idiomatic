//! Monomorphized quiet vs profiled `visit_active` handler for `WalkPassReader`.

use super::profile::{
    bump_idx, clock_timing, merge_breakdown, record_dispatch, record_gate_ns, record_hits,
    record_match_done,
};
use super::{
    PassClock, PassNodeSession, PassStamp, WalkPassReader, WalkPassService, slice_span,
    span_contains_any_rule_hit, trie_is_empty, trie_is_live,
};
use crate::direct_match::concepts::matcher::interface::MatcherSessionServicePort;
use crate::direct_match::concepts::matcher::types::{NodeStep, RootTokenCache, TokenRootAnchor};
use crate::direct_match::concepts::screener::constants::KF_CACHE_TOKS;
use crate::direct_match::concepts::screener::interface::ScreenerServicePort;
use crate::direct_match::concepts::token_roots::interface::{
    TokenRootHit, TokenRootInput, TokenRootsServicePort, TokenRootsSessionServicePort as _,
};
use crate::direct_match::concepts::trie_dispatch::interface::{
    TrieDispatchInput, TrieDispatchSessionServicePort,
};
use crate::direct_match::concepts::vm_ir::schema::{TRIE_EMPTY, TrieId};
use crate::direct_match::schema::{
    BitWord, ClauseId, DirectProgram, KindFlagBits, MatcherTiming, Nanos, SourceBytes,
};
use crate::walk_runner::types::{ActiveDispatch, WalkPhase, WalkProfile};
use instrumentation::Instruments;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_tree::interface::SyntaxTreeServicePort;
use ryo_language::walk::concepts::syntax_tree::schema::NodeFacts;
use ryo_language::{Count, Flag};

/// Compile-time specialization mode keeping quiet and profiled walks on one canonical codepath.
trait VisitMode {
    /// Raised only in the profiled specialization (constant-folded away on the quiet path).
    const PROFILED: Flag;
}

/// Zero-overhead quiet visit mode specialization.
struct QuietMode;
impl VisitMode for QuietMode {
    const PROFILED: Flag = Flag::Lowered;
}

/// Granular per-kind and per-clause profiled visit mode specialization.
struct ProfiledMode;
impl VisitMode for ProfiledMode {
    const PROFILED: Flag = Flag::Raised;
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

/// Return the root `TrieId` for `kidx` when non-empty and live in `trie_live`, else `TRIE_EMPTY`.
#[inline]
fn live_root_trie(
    program: &DirectProgram,
    phase: WalkPhase,
    trie_live: &[BitWord],
    kidx: Count,
) -> TrieId {
    let kind_tries = match phase {
        WalkPhase::Emit => &program.body.kind_tries,
        WalkPhase::Exclude => &program.body.exclude_kind_tries,
    };
    let Some(&trie_id) = kind_tries.get(kidx.0) else {
        return TRIE_EMPTY;
    };
    if trie_is_empty(trie_id) == Flag::Raised || trie_is_live(trie_live, trie_id) == Flag::Lowered {
        return TRIE_EMPTY;
    }
    trie_id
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
    visit_active_mode::<QuietMode, _, _, _, _, _, _>(reader, node, facts, kidx, kf, dispatch)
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
    visit_active_mode::<ProfiledMode, _, _, _, _, _, _>(reader, node, facts, kidx, kf, dispatch)
}

/// Evaluate one candidate node-root clause `cid` against `ctx`.
#[inline]
fn eval_candidate_clause<M, Sc, Tr, I, T, MS, TDS>(
    reader: &mut WalkPassReader<'_, '_, WalkPassService<Sc, Tr, I>, T, MS, TDS>,
    ctx: &ActiveNodeCtx<T::Node>,
    cid: ClauseId,
    session_state: &mut PassNodeSession,
    matcher_clock: &mut PassClock,
    match_acc_ns: &mut u64,
) -> Result<(), WalkError>
where
    M: VisitMode,
    Sc: ScreenerServicePort,
    Tr: TokenRootsServicePort,
    I: Instruments,
    T: SyntaxTreeServicePort,
    MS: MatcherSessionServicePort<T::Node>,
    TDS: TrieDispatchSessionServicePort<T::Node>,
{
    let program = reader.input.program;
    let source = reader.input.source;
    let Some(clause) = program.body.clauses.get(cid.0) else {
        return Ok(());
    };
    if matches!(reader.phase, WalkPhase::Exclude) && clause.exclude_in_root == Flag::Raised {
        let active = reader.owner.screener.active_view();
        if active.has_exclude_rule_hits == Flag::Raised
            && span_contains_any_rule_hit(ctx.facts.span, clause.rule, active.exclude_rule_hits)
                == Flag::Lowered
        {
            return Ok(());
        }
    }
    if *session_state == PassNodeSession::Idle {
        if !reader.extra_anc.is_empty() {
            reader.extra_anc.clear();
        }
        reader.matcher.begin_node(ctx.node, ctx.cache_mode);
        *session_state = PassNodeSession::Begun;
    }
    if M::PROFILED == Flag::Raised
        && let WalkProfile::Profiled(prof) = reader.input.profile
    {
        record_dispatch(prof, ctx.kidx, clause.rule, cid);
    }
    let before_hits = if M::PROFILED == Flag::Raised {
        reader.hits.len()
    } else {
        0
    };
    let t_match = if M::PROFILED == Flag::Raised {
        PassStamp::Recorded(Nanos(reader.owner.instruments.now_ns()))
    } else {
        PassStamp::Unobserved
    };
    let mut nstep = NodeStep {
        source,
        line_starts: &mut reader.owner.line_starts,
        base_ancestors: &reader.ancestors,
        extra_ancestors: &mut reader.extra_anc,
        line_tokens: &[],
        timing: if M::PROFILED == Flag::Raised {
            clock_timing(matcher_clock)
        } else {
            MatcherTiming::Unobserved
        },
    };
    reader.matcher.match_root(
        &mut nstep,
        cid,
        ctx.node,
        ctx.facts,
        clause,
        &mut reader.hits,
    )?;
    if M::PROFILED == Flag::Raised {
        if let (PassStamp::Recorded(start), WalkProfile::Profiled(prof)) =
            (t_match, &mut *reader.input.profile)
        {
            let dt = reader.owner.instruments.now_ns().saturating_sub(start.0);
            *match_acc_ns += dt;
            record_match_done(prof, Nanos(dt), ctx.kidx, clause.rule, cid);
        }
        let added = Count(reader.hits.len() - before_hits);
        if let WalkProfile::Profiled(prof) = reader.input.profile {
            record_hits(prof, clause.rule, cid, added);
        }
    }
    Ok(())
}

/// Execute trie dispatch and root matching for AST node-root clauses on a live `trie_id`.
#[inline]
fn visit_active_nodes<M, Sc, Tr, I, T, MS, TDS>(
    reader: &mut WalkPassReader<'_, '_, WalkPassService<Sc, Tr, I>, T, MS, TDS>,
    ctx: &ActiveNodeCtx<T::Node>,
    trie_id: TrieId,
    nbytes: SourceBytes<'_>,
    matcher_clock: &mut PassClock,
) -> Result<(), WalkError>
where
    M: VisitMode,
    Sc: ScreenerServicePort,
    Tr: TokenRootsServicePort,
    I: Instruments,
    T: SyntaxTreeServicePort,
    MS: MatcherSessionServicePort<T::Node>,
    TDS: TrieDispatchSessionServicePort<T::Node>,
{
    let program = reader.input.program;
    let source = reader.input.source;
    let t_node_loop = if M::PROFILED == Flag::Raised {
        reader.owner.stamp(reader.input.profile)
    } else {
        PassStamp::Unobserved
    };
    let mut match_acc_ns = 0_u64;
    {
        let active = reader.owner.screener.active_view();
        reader.trie_dispatch.dispatch(
            active,
            TrieDispatchInput {
                program,
                source,
                ancestors: &reader.ancestors,
                root: ctx.node,
                root_facts: ctx.facts,
                nbytes,
                trie_id,
            },
            &mut reader.owner.candidates,
        )?;
    }
    let total = reader.owner.candidates.len();
    if total > 0 {
        let mut session_state = PassNodeSession::Idle;
        for idx in 0..total {
            let Some(&cid) = reader.owner.candidates.get(idx) else {
                continue;
            };
            eval_candidate_clause::<M, _, _, _, _, _, _>(
                reader,
                ctx,
                cid,
                &mut session_state,
                matcher_clock,
                &mut match_acc_ns,
            )?;
        }
        reader.owner.candidates.clear();
    }
    if M::PROFILED == Flag::Raised
        && let (PassStamp::Recorded(start), WalkProfile::Profiled(prof)) =
            (t_node_loop, &mut *reader.input.profile)
    {
        let tot = reader.owner.instruments.now_ns().saturating_sub(start.0);
        record_gate_ns(prof, ctx.kidx, Nanos(tot.saturating_sub(match_acc_ns)));
    }
    Ok(())
}

/// Evaluate one AST-owned token-root hit against the matcher.
#[inline]
fn eval_token_root_hit<M, Sc, Tr, I, T, MS, TDS>(
    reader: &mut WalkPassReader<'_, '_, WalkPassService<Sc, Tr, I>, T, MS, TDS>,
    kidx: Count,
    hit: TokenRootHit<T::Node>,
    tok_clock: &mut PassClock,
) -> Result<(), WalkError>
where
    M: VisitMode,
    Sc: ScreenerServicePort,
    Tr: TokenRootsServicePort,
    I: Instruments,
    T: SyntaxTreeServicePort,
    MS: MatcherSessionServicePort<T::Node>,
    TDS: TrieDispatchSessionServicePort<T::Node>,
{
    let program = reader.input.program;
    let source = reader.input.source;
    let Some(clause) = program.body.clauses.get(hit.cid.0) else {
        return Ok(());
    };
    if M::PROFILED == Flag::Raised
        && let WalkProfile::Profiled(prof) = reader.input.profile
    {
        record_dispatch(prof, kidx, clause.rule, hit.cid);
    }
    let before_hits = if M::PROFILED == Flag::Raised {
        reader.hits.len()
    } else {
        0
    };
    let t_match = if M::PROFILED == Flag::Raised {
        reader.owner.stamp(reader.input.profile)
    } else {
        PassStamp::Unobserved
    };
    let mut nstep = NodeStep {
        source,
        line_starts: &mut reader.owner.line_starts,
        base_ancestors: &reader.ancestors,
        extra_ancestors: &mut reader.extra_anc,
        line_tokens: &[],
        timing: if M::PROFILED == Flag::Raised {
            clock_timing(tok_clock)
        } else {
            MatcherTiming::Unobserved
        },
    };
    reader.matcher.match_token_root(
        &mut nstep,
        hit.cid,
        TokenRootAnchor {
            owner: hit.owner,
            token: hit.token,
            field_index: hit.field_index,
        },
        clause,
        &mut reader.hits,
    )?;
    if M::PROFILED == Flag::Raised {
        if let (PassStamp::Recorded(start), WalkProfile::Profiled(prof)) =
            (t_match, &mut *reader.input.profile)
        {
            let dt = reader.owner.instruments.now_ns().saturating_sub(start.0);
            record_match_done(prof, Nanos(dt), kidx, clause.rule, hit.cid);
        }
        let added = Count(reader.hits.len() - before_hits);
        if let WalkProfile::Profiled(prof) = reader.input.profile {
            record_hits(prof, clause.rule, hit.cid, added);
        }
    }
    Ok(())
}

/// Execute AST-owned token-root evaluation and matching on `ctx.node`.
#[inline]
fn visit_active_tokens<M, Sc, Tr, I, T, MS, TDS>(
    reader: &mut WalkPassReader<'_, '_, WalkPassService<Sc, Tr, I>, T, MS, TDS>,
    ctx: &ActiveNodeCtx<T::Node>,
    nbytes: SourceBytes<'_>,
    matcher_clock: &mut PassClock,
) -> Result<(), WalkError>
where
    M: VisitMode,
    Sc: ScreenerServicePort,
    Tr: TokenRootsServicePort,
    I: Instruments,
    T: SyntaxTreeServicePort,
    MS: MatcherSessionServicePort<T::Node>,
    TDS: TrieDispatchSessionServicePort<T::Node>,
{
    let program = reader.input.program;
    let source = reader.input.source;
    let mut tok_clock = if M::PROFILED == Flag::Raised {
        reader.new_clock()
    } else {
        PassClock::Unobserved
    };
    let t_tok = if M::PROFILED == Flag::Raised {
        reader.owner.stamp(reader.input.profile)
    } else {
        PassStamp::Unobserved
    };
    {
        let active = reader.owner.screener.active_view();
        let mut tr = Tr::Session::from((&mut reader.owner.token_roots, reader.tree));
        tr.eval_node(
            active,
            TokenRootInput {
                program,
                source,
                line_starts: &mut reader.owner.line_starts,
                token_plan: reader.token_plan,
                node: ctx.node,
                facts: ctx.facts,
                ancestors: &reader.ancestors,
                nbytes,
            },
            &mut reader.token_hits,
        )?;
    }
    let total = reader.token_hits.len();
    if total > 0 {
        if !reader.extra_anc.is_empty() {
            reader.extra_anc.clear();
        }
        for idx in 0..total {
            let Some(&hit) = reader.token_hits.get(idx) else {
                continue;
            };
            eval_token_root_hit::<M, _, _, _, _, _, _>(reader, ctx.kidx, hit, &mut tok_clock)?;
        }
    }
    if M::PROFILED == Flag::Raised {
        if let (PassStamp::Recorded(start), WalkProfile::Profiled(prof)) =
            (t_tok, &mut *reader.input.profile)
        {
            prof.walk.token_root_ns += reader.owner.instruments.now_ns().saturating_sub(start.0);
        }
        if let (PassClock::Recorded(dst), PassClock::Recorded(src)) = (matcher_clock, tok_clock) {
            merge_breakdown(dst, src);
        }
    }
    Ok(())
}

/// Monomorphized quiet/profiled entry point for active AST and token-root matching.
#[inline]
fn visit_active_mode<M, Sc, Tr, I, T, MS, TDS>(
    reader: &mut WalkPassReader<'_, '_, WalkPassService<Sc, Tr, I>, T, MS, TDS>,
    node: T::Node,
    facts: NodeFacts,
    kidx: Count,
    kf: KindFlagBits,
    dispatch: ActiveDispatch,
) -> Result<(), WalkError>
where
    M: VisitMode,
    Sc: ScreenerServicePort,
    Tr: TokenRootsServicePort,
    I: Instruments,
    T: SyntaxTreeServicePort,
    MS: MatcherSessionServicePort<T::Node>,
    TDS: TrieDispatchSessionServicePort<T::Node>,
{
    let t_visit = if M::PROFILED == Flag::Raised {
        reader.owner.stamp(reader.input.profile)
    } else {
        PassStamp::Unobserved
    };
    if M::PROFILED == Flag::Raised
        && let WalkProfile::Profiled(prof) = reader.input.profile
    {
        prof.nodes_visited.0 += 1;
        bump_idx(&mut prof.per_kind_nodes, kidx, Count(1));
    }
    let mut matcher_clock = if M::PROFILED == Flag::Raised {
        reader.new_clock()
    } else {
        PassClock::Unobserved
    };
    let has_n = matches!(dispatch, ActiveDispatch::NodeOnly | ActiveDispatch::Both);
    let chk_t = matches!(dispatch, ActiveDispatch::TokenOnly | ActiveDispatch::Both);
    let trie_id = if has_n {
        let active = reader.owner.screener.active_view();
        live_root_trie(reader.input.program, reader.phase, active.trie_live, kidx)
    } else {
        TRIE_EMPTY
    };
    let run_n = trie_is_empty(trie_id) == Flag::Lowered;
    if run_n || chk_t {
        let nbytes = slice_span(reader.input.source, facts.span)?;
        let ctx = ActiveNodeCtx {
            node,
            facts,
            kidx,
            cache_mode: if (kf.0 & KF_CACHE_TOKS) != 0 {
                RootTokenCache::Cache
            } else {
                RootTokenCache::Direct
            },
        };
        if run_n {
            visit_active_nodes::<M, _, _, _, _, _, _>(
                reader,
                &ctx,
                trie_id,
                nbytes,
                &mut matcher_clock,
            )?;
        }
        if chk_t {
            visit_active_tokens::<M, _, _, _, _, _, _>(reader, &ctx, nbytes, &mut matcher_clock)?;
        }
    }
    if M::PROFILED == Flag::Raised
        && let (PassStamp::Recorded(start), WalkProfile::Profiled(prof)) =
            (t_visit, &mut *reader.input.profile)
    {
        prof.walk.visitor_ns += reader.owner.instruments.now_ns().saturating_sub(start.0);
        if let PassClock::Recorded(bd) = matcher_clock {
            merge_breakdown(&mut prof.walk.matcher, bd);
        }
    }
    Ok(())
}
