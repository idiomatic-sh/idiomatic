//! Ancestor axis adapter (`parent`, `nearest`, `ancestor`) unified over static `KindSpec`.

use super::super::constants::UNRESOLVED_FI;
use super::super::interface::MatcherServicePort;
use super::super::types::{AncAxisQuery, AncDelta, AncMode, AxisEval, AxisStep, Cand, MatchFlow};
use super::{MatcherSessionService, cache, local};
use crate::direct_match::concepts::vm_ir::schema::{AncScope, AxisExec};
use crate::direct_match::schema::MatcherObserver;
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
    for &stop_kind in stops {
        if stop_kind == kind {
            return Flag::Raised;
        }
    }
    Flag::Lowered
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

/// Borrowed execution stage for `axes_ancestors.rs`.
pub(super) struct AxesAncestorsStage<'m, S> {
    /// Borrowed matcher session service.
    pub(super) svc: &'m mut S,
}

impl<Owner, T, O> AxesAncestorsStage<'_, MatcherSessionService<'_, Owner, T, O>>
where
    Owner: MatcherServicePort,
    T: SyntaxTreeServicePort,
    O: MatcherObserver,
{
    /// Evaluate one kind-matched ancestor frame using pre-fetched `anc_facts` with optional stack tracking.
    fn eval_anc_candidate_with_facts(
        &mut self,
        axis: &mut AxisEval<'_, '_, '_, T::Node>,
        target: AncFrameSlice<T::Node>,
        anc_facts: NodeFacts,
        anc: AncScope,
    ) -> Result<AxisStep, WalkError> {
        if anc != AncScope::Track {
            return super::session::SessionStage { svc: self.svc }.step_cand(
                axis,
                Cand::Node {
                    node: target.frame.node,
                    facts: anc_facts,
                    fi: UNRESOLVED_FI,
                },
            );
        }
        let saved_base = axis.run.step.base_ancestors;
        let saved_counts_pos = self.svc.state.save_anc_counts();
        let tail_start = self.svc.state.anc_save.len();
        let tail_len = axis
            .run
            .step
            .extra_ancestors
            .len()
            .saturating_sub(target.next_extra_len);
        let mut prep_res: Result<(), WalkError> = Ok(());
        if tail_len > 0 {
            if let Some(tail) = axis.run.step.extra_ancestors.get(target.next_extra_len..) {
                self.svc.state.anc_save.extend_from_slice(tail);
                prep_res = cache::anc_counts_sub_slice(
                    &mut self.svc.state.anc_query_counts,
                    axis.run.anc_count_queries,
                    tail,
                );
            }
            axis.run
                .step
                .extra_ancestors
                .truncate(target.next_extra_len);
        }
        if prep_res.is_ok()
            && let Some(removed_base) = saved_base.get(target.next_base_len..)
        {
            prep_res = cache::anc_counts_sub_slice(
                &mut self.svc.state.anc_query_counts,
                axis.run.anc_count_queries,
                removed_base,
            );
        }
        axis.sess.anc_delta = AncDelta::Truncated {
            saved_base_len: Count(saved_base.len()),
            ne: Count(target.next_extra_len),
            tail_start: Count(tail_start),
            tail_len: Count(tail_len),
        };
        let step_out = match prep_res {
            Ok(()) => match saved_base.get(..target.next_base_len) {
                Some(new_base) => {
                    axis.run.step.base_ancestors = new_base;
                    super::session::SessionStage { svc: self.svc }.step_cand(
                        axis,
                        Cand::Node {
                            node: target.frame.node,
                            facts: anc_facts,
                            fi: UNRESOLVED_FI,
                        },
                    )
                }
                None => Err(WalkError::Library),
            },
            Err(err) => Err(err),
        };
        let restore_res = self.svc.state.restore_anc_counts(saved_counts_pos);
        axis.run.step.base_ancestors = saved_base;
        let tail_restore = if tail_len > 0 {
            let tail_end = tail_start.checked_add(tail_len).ok_or(WalkError::Library);
            let copy_res = match tail_end.and_then(|end| {
                self.svc
                    .state
                    .anc_save
                    .get(tail_start..end)
                    .ok_or(WalkError::Library)
            }) {
                Ok(restored) => {
                    axis.run.step.extra_ancestors.extend_from_slice(restored);
                    Ok(())
                }
                Err(err) => Err(err),
            };
            self.svc.state.truncate_anc_save(tail_start);
            copy_res
        } else {
            Ok(())
        };
        axis.sess.anc_delta = AncDelta::Unchanged;
        let step = step_out?;
        restore_res?;
        tail_restore?;
        Ok(step)
    }

    /// Evaluate one kind-matched parent frame with probe memoization and stack tracking.
    fn eval_anc_candidate_memoized(
        &mut self,
        axis: &mut AxisEval<'_, '_, '_, T::Node>,
        target: AncFrameSlice<T::Node>,
        query: &AncAxisQuery<'_>,
    ) -> Result<AxisStep, WalkError> {
        let frame = target.frame;
        let anc_facts = self.svc.tree.node(frame.node);
        let memo_key = (
            query.memo_id,
            NodeIdentity {
                start: anc_facts.span.start,
                end: anc_facts.span.end,
                kind: frame.kind,
            },
        );
        let cached = self
            .svc
            .state
            .anc_probe_memo
            .get(&memo_key)
            .copied()
            .filter(|&(node_slot, _)| {
                self.svc.state.memo_node_matches(node_slot, frame.node) == Flag::Raised
            });
        if let Some((_, matched)) = cached {
            if matched == Flag::Raised {
                axis.sess.cand_count.0 += 1;
                return Ok(if axis.sess.exec() == AxisExec::ProbeAbsent {
                    AxisStep::Abort
                } else {
                    AxisStep::Done
                });
            }
            return Ok(AxisStep::More);
        }
        let res = self.eval_anc_candidate_with_facts(axis, target, anc_facts, query.anc)?;
        let matched = if matches!(res, AxisStep::Done | AxisStep::Abort) {
            Flag::Raised
        } else {
            Flag::Lowered
        };
        self.svc.state.maybe_evict_memos();
        let node_slot = self.svc.state.intern_memo_node(frame.node)?;
        *self
            .svc
            .state
            .anc_probe_memo
            .entry(memo_key)
            .or_insert((node_slot, matched)) = (node_slot, matched);
        Ok(res)
    }

    /// Execute a memoized `Ancestor` or `Nearest` probe with O(D) amortized chain memoization.
    fn exec_anc_chain_memoized(
        &mut self,
        axis: &mut AxisEval<'_, '_, '_, T::Node>,
        token_owner: TokenOwnerFrame<T::Node>,
        total: usize,
        query: &AncAxisQuery<'_>,
    ) -> Result<AxisStep, WalkError> {
        let scratch_base = self.svc.state.anc_chain_scratch.len();
        let walk_res = (|| -> Result<(Flag, AxisStep), WalkError> {
            for step_idx in 0..total {
                let AncStepTarget::Frame(target) = anc_frame_at(
                    token_owner,
                    axis.run.step.extra_ancestors,
                    axis.run.step.base_ancestors,
                    step_idx,
                ) else {
                    break;
                };
                let frame = target.frame;
                let anc_facts = self.svc.tree.node(frame.node);
                let id = NodeIdentity {
                    start: anc_facts.span.start,
                    end: anc_facts.span.end,
                    kind: frame.kind,
                };
                let memo_key = (query.memo_id, id);
                if let Some(&(_, matched)) =
                    self.svc
                        .state
                        .anc_chain_memo
                        .get(&memo_key)
                        .filter(|&&(node_slot, _)| {
                            self.svc.state.memo_node_matches(node_slot, frame.node) == Flag::Raised
                        })
                {
                    let step_res = if matched == Flag::Raised {
                        axis.sess.cand_count.0 += 1;
                        if axis.sess.exec() == AxisExec::ProbeAbsent {
                            AxisStep::Abort
                        } else {
                            AxisStep::Done
                        }
                    } else {
                        AxisStep::More
                    };
                    return Ok((matched, step_res));
                }
                self.svc.state.anc_chain_scratch.push((id, frame.node));
                if stops_contain(query.stops, frame.kind) == Flag::Raised {
                    return Ok((Flag::Lowered, AxisStep::More));
                }
                if local::kind_spec_matches(query.kinds, frame.kind) == Flag::Raised {
                    let res =
                        self.eval_anc_candidate_with_facts(axis, target, anc_facts, query.anc)?;
                    if res != AxisStep::More {
                        return Ok((Flag::Raised, res));
                    }
                    if query.mode == AncMode::Nearest {
                        return Ok((Flag::Lowered, AxisStep::More));
                    }
                }
            }
            Ok((Flag::Lowered, AxisStep::More))
        })();
        match walk_res {
            Ok((chain_matched, step_res)) => {
                let scratch_end = self.svc.state.anc_chain_scratch.len();
                for idx in (scratch_base..scratch_end).rev() {
                    if let Some(&(id, node)) = self.svc.state.anc_chain_scratch.get(idx) {
                        self.svc.state.maybe_evict_memos();
                        let memo_key = (query.memo_id, id);
                        let node_slot = self.svc.state.intern_memo_node(node)?;
                        *self
                            .svc
                            .state
                            .anc_chain_memo
                            .entry(memo_key)
                            .or_insert((node_slot, chain_matched)) = (node_slot, chain_matched);
                    }
                }
                self.svc.state.truncate_anc_chain_scratch(scratch_base);
                Ok(step_res)
            }
            Err(err) => {
                self.svc.state.truncate_anc_chain_scratch(scratch_base);
                Err(err)
            }
        }
    }

    /// Execute `parent`, `nearest`, or `ancestor` axis traversal over the live ancestor stack.
    #[inline]
    pub(super) fn exec_anc_axis(
        &mut self,
        axis: &mut AxisEval<'_, '_, '_, T::Node>,
        owner: Cand<T::Node>,
        query: AncAxisQuery<'_>,
    ) -> Result<MatchFlow, WalkError> {
        let extra_len = axis.run.step.extra_ancestors.len();
        let base_len = axis.run.step.base_ancestors.len();
        let token_owner = match owner {
            Cand::Token {
                owner: owner_frame, ..
            } if axis
                .run
                .step
                .extra_ancestors
                .last()
                .or_else(|| axis.run.step.base_ancestors.last())
                .is_none_or(|last| last.node != owner_frame.node) =>
            {
                TokenOwnerFrame::Present(owner_frame)
            }
            Cand::Node { .. } | Cand::Token { .. } => TokenOwnerFrame::None,
        };
        let extra_owner = usize::from(matches!(token_owner, TokenOwnerFrame::Present(_)));
        let total = extra_owner + extra_len + base_len;
        let memo_active = query.memo_id.0 != 0
            && self.svc.state.key_stack.is_empty()
            && matches!(
                axis.sess.exec(),
                AxisExec::ProbeExists | AxisExec::ProbeAbsent
            );
        if memo_active && matches!(query.mode, AncMode::Ancestor | AncMode::Nearest) {
            let step_res = self.exec_anc_chain_memoized(axis, token_owner, total, &query)?;
            return super::session::SessionStage { svc: self.svc }.finish_axis(axis, step_res);
        }
        let mut step_res = AxisStep::More;
        for step_idx in 0..total {
            let AncStepTarget::Frame(target) = anc_frame_at(
                token_owner,
                axis.run.step.extra_ancestors,
                axis.run.step.base_ancestors,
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
                    self.eval_anc_candidate_memoized(axis, target, &query)?
                } else {
                    let anc_facts = self.svc.tree.node(target.frame.node);
                    self.eval_anc_candidate_with_facts(axis, target, anc_facts, query.anc)?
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
        super::session::SessionStage { svc: self.svc }.finish_axis(axis, step_res)
    }
}
