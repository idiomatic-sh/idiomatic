//! Ancestor axis adapter (`parent`, `nearest`, `ancestor`) unified over static `KindSpec`.

use super::super::constants::UNRESOLVED_FI;
use super::super::interface::MatcherServicePort;
use super::super::types::{
    AncAxisQuery, AncDelta, AncMode, AxisSession, AxisStep, Cand, MatchFlow, VmRun,
};
use super::{MatcherSessionService, cache, local, session};
use crate::direct_match::concepts::vm_ir::schema::{AncScope, AxisExec};
use crate::direct_match::schema::NodeIdentity;
use crate::direct_walk::schema::AncestorFrame;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_tree::interface::SyntaxTreeServicePort;
use ryo_language::walk::concepts::syntax_tree::schema::NodeFacts;
use ryo_language::{Count, Flag, KindBits};

/// Optional leading token-owner frame prepended to the ancestor chain.
#[derive(Clone, Copy)]
enum TokenOwnerFrame<Node> {
    /// No extra owner frame needed (node candidate or owner already on stack).
    None,
    /// Prepend this enclosing AST frame for a token candidate.
    Present(AncestorFrame<Node>),
}

/// Resolved ancestor frame and remaining `(base_len, extra_len)` prefixes above it.
#[derive(Clone, Copy)]
struct AncFrameSlice<Node> {
    /// Ancestor frame at this step.
    frame: AncestorFrame<Node>,
    /// Remaining `base_ancestors` prefix length above `frame`.
    next_base_len: usize,
    /// Remaining `extra_ancestors` prefix length above `frame`.
    next_extra_len: usize,
}

/// Outcome of indexing into the combined ancestor stack.
#[derive(Clone, Copy)]
enum AncStepTarget<Node> {
    /// Ancestor step index was out of range.
    Missing,
    /// Valid ancestor frame and prefix lengths above it.
    Frame(AncFrameSlice<Node>),
}

/// Return `Flag::Raised` when `stops` is non-empty and contains `kind`.
#[inline]
fn stops_contain(stops: &[KindBits], kind: KindBits) -> Flag {
    if !stops.is_empty() && stops.contains(&kind) {
        Flag::Raised
    } else {
        Flag::Lowered
    }
}

/// Release `anc_chain_scratch` back to `scratch_base` without freeing intra-file capacity.
#[inline]
fn release_anc_chain_scratch<Node>(scratch: &mut Vec<(NodeIdentity, Node)>, scratch_base: usize) {
    scratch.truncate(scratch_base);
}

/// Resolve the `step_idx`-th enclosing ancestor frame and remaining stack lengths above it.
#[inline]
fn anc_frame_at<Node>(
    token_owner: TokenOwnerFrame<Node>,
    extra: &[AncestorFrame<Node>],
    base: &[AncestorFrame<Node>],
    step_idx: usize,
) -> AncStepTarget<Node>
where
    Node: Copy,
{
    let extra_len = extra.len();
    let base_len = base.len();
    match token_owner {
        TokenOwnerFrame::Present(owner_frame) => {
            if step_idx == 0 {
                AncStepTarget::Frame(AncFrameSlice {
                    frame: owner_frame,
                    next_base_len: base_len,
                    next_extra_len: extra_len,
                })
            } else if step_idx - 1 < extra_len {
                let idx = extra_len - step_idx;
                match extra.get(idx).copied() {
                    Some(frame) => AncStepTarget::Frame(AncFrameSlice {
                        frame,
                        next_base_len: base_len,
                        next_extra_len: idx,
                    }),
                    None => AncStepTarget::Missing,
                }
            } else {
                let offset = step_idx - 1 - extra_len;
                let Some(idx) = base_len.checked_sub(1 + offset) else {
                    return AncStepTarget::Missing;
                };
                match base.get(idx).copied() {
                    Some(frame) => AncStepTarget::Frame(AncFrameSlice {
                        frame,
                        next_base_len: idx,
                        next_extra_len: 0,
                    }),
                    None => AncStepTarget::Missing,
                }
            }
        }
        TokenOwnerFrame::None => {
            if step_idx < extra_len {
                let idx = extra_len - 1 - step_idx;
                match extra.get(idx).copied() {
                    Some(frame) => AncStepTarget::Frame(AncFrameSlice {
                        frame,
                        next_base_len: base_len,
                        next_extra_len: idx,
                    }),
                    None => AncStepTarget::Missing,
                }
            } else {
                let offset = step_idx - extra_len;
                let Some(idx) = base_len.checked_sub(1 + offset) else {
                    return AncStepTarget::Missing;
                };
                match base.get(idx).copied() {
                    Some(frame) => AncStepTarget::Frame(AncFrameSlice {
                        frame,
                        next_base_len: idx,
                        next_extra_len: 0,
                    }),
                    None => AncStepTarget::Missing,
                }
            }
        }
    }
}

/// Step one ancestor candidate while temporarily truncating and restoring the ancestor stack.
fn step_anc_tracked<Owner, T>(
    session_svc: &mut MatcherSessionService<'_, Owner, T>,
    run: &mut VmRun<'_, '_, T::Node>,
    target: AncFrameSlice<T::Node>,
    anc_facts: NodeFacts,
    sess: &mut AxisSession,
) -> Result<AxisStep, WalkError>
where
    Owner: MatcherServicePort,
    T: SyntaxTreeServicePort,
{
    let saved_base = run.step.base_ancestors;
    let saved_counts_pos = cache::anc_counts_save(
        &session_svc.state.anc_query_counts,
        &mut session_svc.state.anc_query_save,
    );
    let tail_start = session_svc.state.anc_save.len();
    let tail_len = run
        .step
        .extra_ancestors
        .len()
        .saturating_sub(target.next_extra_len);
    if tail_len > 0 {
        if let Some(tail) = run.step.extra_ancestors.get(target.next_extra_len..) {
            session_svc.state.anc_save.extend_from_slice(tail);
            cache::anc_counts_sub_slice(
                &mut session_svc.state.anc_query_counts,
                run.anc_count_queries,
                tail,
            );
        }
        run.step.extra_ancestors.truncate(target.next_extra_len);
    }
    if let Some(removed_base) = saved_base.get(target.next_base_len..) {
        cache::anc_counts_sub_slice(
            &mut session_svc.state.anc_query_counts,
            run.anc_count_queries,
            removed_base,
        );
    }
    sess.anc_delta = AncDelta::Truncated {
        saved_base_len: Count(saved_base.len()),
        ne: Count(target.next_extra_len),
        tail_start: Count(tail_start),
        tail_len: Count(tail_len),
    };
    run.step.base_ancestors = saved_base
        .get(..target.next_base_len)
        .ok_or(WalkError::Library)?;
    let step_out = session::step_cand(
        session_svc,
        run,
        sess,
        Cand::Node {
            node: target.frame.node,
            facts: anc_facts,
            fi: UNRESOLVED_FI,
        },
    );
    cache::anc_counts_restore(
        &mut session_svc.state.anc_query_counts,
        &mut session_svc.state.anc_query_save,
        saved_counts_pos,
    );
    run.step.base_ancestors = saved_base;
    if tail_len > 0 {
        if let Some(restored) = session_svc
            .state
            .anc_save
            .get(tail_start..tail_start + tail_len)
        {
            run.step.extra_ancestors.extend_from_slice(restored);
        }
        session_svc.state.anc_save.truncate(tail_start);
    }
    sess.anc_delta = AncDelta::Unchanged;
    step_out
}

/// Evaluate one kind-matched ancestor frame using pre-fetched `anc_facts`.
#[inline]
fn eval_anc_candidate_with_facts<Owner, T>(
    session_svc: &mut MatcherSessionService<'_, Owner, T>,
    run: &mut VmRun<'_, '_, T::Node>,
    target: AncFrameSlice<T::Node>,
    anc_facts: NodeFacts,
    anc: AncScope,
    sess: &mut AxisSession,
) -> Result<AxisStep, WalkError>
where
    Owner: MatcherServicePort,
    T: SyntaxTreeServicePort,
{
    if anc == AncScope::Track {
        step_anc_tracked(session_svc, run, target, anc_facts, sess)
    } else {
        session::step_cand(
            session_svc,
            run,
            sess,
            Cand::Node {
                node: target.frame.node,
                facts: anc_facts,
                fi: UNRESOLVED_FI,
            },
        )
    }
}

/// Evaluate one kind-matched ancestor frame without probe memoization.
fn eval_anc_candidate_uncached<Owner, T>(
    session_svc: &mut MatcherSessionService<'_, Owner, T>,
    run: &mut VmRun<'_, '_, T::Node>,
    target: AncFrameSlice<T::Node>,
    query: &AncAxisQuery<'_>,
    sess: &mut AxisSession,
) -> Result<AxisStep, WalkError>
where
    Owner: MatcherServicePort,
    T: SyntaxTreeServicePort,
{
    let anc_facts = session_svc.tree.node(target.frame.node);
    eval_anc_candidate_with_facts(session_svc, run, target, anc_facts, query.anc, sess)
}

/// Evaluate one kind-matched parent frame with probe memoization and stack tracking.
fn eval_anc_candidate_memoized<Owner, T>(
    session_svc: &mut MatcherSessionService<'_, Owner, T>,
    run: &mut VmRun<'_, '_, T::Node>,
    target: AncFrameSlice<T::Node>,
    query: &AncAxisQuery<'_>,
    sess: &mut AxisSession,
) -> Result<AxisStep, WalkError>
where
    Owner: MatcherServicePort,
    T: SyntaxTreeServicePort,
{
    let frame = target.frame;
    let anc_facts = session_svc.tree.node(frame.node);
    let memo_key = (
        query.memo_id,
        NodeIdentity {
            start: anc_facts.span.start,
            end: anc_facts.span.end,
            kind: frame.kind,
        },
    );
    let cached = session_svc
        .state
        .anc_probe_memo
        .get(&memo_key)
        .copied()
        .filter(|&(node, _)| node == frame.node);
    if let Some((_, matched)) = cached {
        if matched == Flag::Raised {
            sess.cand_count.0 += 1;
            return Ok(if sess.exec() == AxisExec::ProbeAbsent {
                AxisStep::Abort
            } else {
                AxisStep::Done
            });
        }
        return Ok(AxisStep::More);
    }
    let res = eval_anc_candidate_with_facts(session_svc, run, target, anc_facts, query.anc, sess)?;
    let matched = if matches!(res, AxisStep::Done | AxisStep::Abort) {
        Flag::Raised
    } else {
        Flag::Lowered
    };
    *session_svc
        .state
        .anc_probe_memo
        .entry(memo_key)
        .or_insert((frame.node, matched)) = (frame.node, matched);
    Ok(res)
}

/// Walk upward for memoized `Ancestor` or `Nearest` probe, stopping at the first cached frame.
fn walk_anc_chain_memoized<Owner, T>(
    session_svc: &mut MatcherSessionService<'_, Owner, T>,
    run: &mut VmRun<'_, '_, T::Node>,
    token_owner: TokenOwnerFrame<T::Node>,
    total: usize,
    query: &AncAxisQuery<'_>,
    sess: &mut AxisSession,
) -> Result<(Flag, AxisStep), WalkError>
where
    Owner: MatcherServicePort,
    T: SyntaxTreeServicePort,
{
    for step_idx in 0..total {
        let AncStepTarget::Frame(target) = anc_frame_at(
            token_owner,
            run.step.extra_ancestors,
            run.step.base_ancestors,
            step_idx,
        ) else {
            break;
        };
        let frame = target.frame;
        let anc_facts = session_svc.tree.node(frame.node);
        let id = NodeIdentity {
            start: anc_facts.span.start,
            end: anc_facts.span.end,
            kind: frame.kind,
        };
        let memo_key = (query.memo_id, id);
        if let Some(&(_, matched)) = session_svc
            .state
            .anc_chain_memo
            .get(&memo_key)
            .filter(|&&(node, _)| node == frame.node)
        {
            let step_res = if matched == Flag::Raised {
                sess.cand_count.0 += 1;
                if sess.exec() == AxisExec::ProbeAbsent {
                    AxisStep::Abort
                } else {
                    AxisStep::Done
                }
            } else {
                AxisStep::More
            };
            return Ok((matched, step_res));
        }
        session_svc.state.anc_chain_scratch.push((id, frame.node));
        if stops_contain(query.stops, frame.kind) == Flag::Raised {
            return Ok((Flag::Lowered, AxisStep::More));
        }
        let kind_hit = local::kind_spec_matches(query.kinds, frame.kind);
        if kind_hit == Flag::Raised {
            let res = eval_anc_candidate_with_facts(
                session_svc,
                run,
                target,
                anc_facts,
                query.anc,
                sess,
            )?;
            if res != AxisStep::More {
                return Ok((Flag::Raised, res));
            }
            if query.mode == AncMode::Nearest {
                return Ok((Flag::Lowered, AxisStep::More));
            }
        }
    }
    Ok((Flag::Lowered, AxisStep::More))
}

/// Execute a memoized `Ancestor` or `Nearest` probe with O(D) amortized chain memoization.
fn exec_anc_chain_memoized<Owner, T>(
    session_svc: &mut MatcherSessionService<'_, Owner, T>,
    run: &mut VmRun<'_, '_, T::Node>,
    token_owner: TokenOwnerFrame<T::Node>,
    total: usize,
    query: &AncAxisQuery<'_>,
    sess: &mut AxisSession,
) -> Result<AxisStep, WalkError>
where
    Owner: MatcherServicePort,
    T: SyntaxTreeServicePort,
{
    let scratch_base = session_svc.state.anc_chain_scratch.len();
    let walk_res = walk_anc_chain_memoized(session_svc, run, token_owner, total, query, sess);
    match walk_res {
        Ok((chain_matched, step_res)) => {
            let scratch_end = session_svc.state.anc_chain_scratch.len();
            for idx in (scratch_base..scratch_end).rev() {
                if let Some(&(id, node)) = session_svc.state.anc_chain_scratch.get(idx) {
                    let memo_key = (query.memo_id, id);
                    *session_svc
                        .state
                        .anc_chain_memo
                        .entry(memo_key)
                        .or_insert((node, chain_matched)) = (node, chain_matched);
                }
            }
            release_anc_chain_scratch(&mut session_svc.state.anc_chain_scratch, scratch_base);
            Ok(step_res)
        }
        Err(err) => {
            release_anc_chain_scratch(&mut session_svc.state.anc_chain_scratch, scratch_base);
            Err(err)
        }
    }
}

/// Execute `parent`, `nearest`, or `ancestor` axis traversal over the live ancestor stack.
#[inline]
pub(super) fn exec_anc_axis<Owner, T>(
    session_svc: &mut MatcherSessionService<'_, Owner, T>,
    run: &mut VmRun<'_, '_, T::Node>,
    owner: Cand<T::Node>,
    query: AncAxisQuery<'_>,
    mut sess: AxisSession,
) -> Result<MatchFlow, WalkError>
where
    Owner: MatcherServicePort,
    T: SyntaxTreeServicePort,
{
    let extra_len = run.step.extra_ancestors.len();
    let base_len = run.step.base_ancestors.len();
    let token_owner = match owner {
        Cand::Token {
            owner: owner_frame, ..
        } if run
            .step
            .extra_ancestors
            .last()
            .or_else(|| run.step.base_ancestors.last())
            .is_none_or(|last| last.node != owner_frame.node) =>
        {
            TokenOwnerFrame::Present(owner_frame)
        }
        Cand::Node { .. } | Cand::Token { .. } => TokenOwnerFrame::None,
    };
    let extra_owner = usize::from(matches!(token_owner, TokenOwnerFrame::Present(_)));
    let total = extra_owner + extra_len + base_len;
    let memo_active = query.memo_id.0 != 0
        && session_svc.state.key_stack.is_empty()
        && matches!(sess.exec(), AxisExec::ProbeExists | AxisExec::ProbeAbsent);
    if memo_active && matches!(query.mode, AncMode::Ancestor | AncMode::Nearest) {
        let step_res =
            exec_anc_chain_memoized(session_svc, run, token_owner, total, &query, &mut sess)?;
        return session::finish_axis(session_svc, run, &sess, step_res);
    }
    let mut step_res = AxisStep::More;
    for step_idx in 0..total {
        let AncStepTarget::Frame(target) = anc_frame_at(
            token_owner,
            run.step.extra_ancestors,
            run.step.base_ancestors,
            step_idx,
        ) else {
            break;
        };
        if stops_contain(query.stops, target.frame.kind) == Flag::Raised {
            break;
        }
        let kind_hit = local::kind_spec_matches(query.kinds, target.frame.kind);
        if kind_hit == Flag::Raised {
            let res = if memo_active {
                eval_anc_candidate_memoized(session_svc, run, target, &query, &mut sess)?
            } else {
                eval_anc_candidate_uncached(session_svc, run, target, &query, &mut sess)?
            };
            if res != AxisStep::More {
                step_res = res;
                break;
            }
        }
        if query.mode == AncMode::Parent
            || (query.mode == AncMode::Nearest && kind_hit == Flag::Raised)
        {
            break;
        }
    }
    session::finish_axis(session_svc, run, &sess, step_res)
}
