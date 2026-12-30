//! Ancestor axis adapter (`parent`, `nearest`, `ancestor`) unified over static `KindSpec`.

use super::super::constants::UNRESOLVED_FI;
use super::super::interface::MatcherServicePort;
use super::super::schema::{
    AncAxisQuery, AncChainEntry, AncDelta, AncMode, AxisStep, EdgeNodeKey, MatchFlow,
    MemoProbeEntry,
};
use super::super::types::{AxisEval, Cand};
use super::{
    AncChainWalkResult, AncFrameSlice, AncStepTarget, MatcherSessionService, TokenOwnerFrame,
    anc_counts, local,
};
use crate::direct_match::concepts::vm_ir::schema::{AncScope, AxisExec};
use crate::direct_match::schema::NodeIdentity;
use crate::direct_walk::schema::AncestorFrame;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_tree::interface::SyntaxTreeServicePort;
use ryo_language::walk::concepts::syntax_tree::schema::NodeFacts;
use ryo_language::{Count, Flag};

/// Resolve the `step_idx`-th enclosing ancestor frame and remaining stack lengths above it.
#[inline]
fn anc_frame_at<Node>(
    token_owner: TokenOwnerFrame<Node>,
    extra: &[AncestorFrame<Node>],
    base: &[AncestorFrame<Node>],
    step_idx: Count,
) -> AncStepTarget<Node>
where
    Node: Copy,
{
    let extra_len = extra.len();
    let base_len = base.len();
    match token_owner {
        TokenOwnerFrame::Present(owner_frame) => {
            if step_idx.0 == 0 {
                AncStepTarget::Frame(AncFrameSlice {
                    frame: owner_frame,
                    next_base_len: Count(base_len),
                    next_extra_len: Count(extra_len),
                })
            } else if step_idx.0 - 1 < extra_len {
                let idx = extra_len - step_idx.0;
                match extra.get(idx).copied() {
                    Some(frame) => AncStepTarget::Frame(AncFrameSlice {
                        frame,
                        next_base_len: Count(base_len),
                        next_extra_len: Count(idx),
                    }),
                    None => AncStepTarget::Missing,
                }
            } else {
                let offset = step_idx.0 - 1 - extra_len;
                let Some(idx) = base_len.checked_sub(1 + offset) else {
                    return AncStepTarget::Missing;
                };
                match base.get(idx).copied() {
                    Some(frame) => AncStepTarget::Frame(AncFrameSlice {
                        frame,
                        next_base_len: Count(idx),
                        next_extra_len: Count(0),
                    }),
                    None => AncStepTarget::Missing,
                }
            }
        }
        TokenOwnerFrame::None => {
            if step_idx.0 < extra_len {
                let idx = extra_len - 1 - step_idx.0;
                match extra.get(idx).copied() {
                    Some(frame) => AncStepTarget::Frame(AncFrameSlice {
                        frame,
                        next_base_len: Count(base_len),
                        next_extra_len: Count(idx),
                    }),
                    None => AncStepTarget::Missing,
                }
            } else {
                let offset = step_idx.0 - extra_len;
                let Some(idx) = base_len.checked_sub(1 + offset) else {
                    return AncStepTarget::Missing;
                };
                match base.get(idx).copied() {
                    Some(frame) => AncStepTarget::Frame(AncFrameSlice {
                        frame,
                        next_base_len: Count(idx),
                        next_extra_len: Count(0),
                    }),
                    None => AncStepTarget::Missing,
                }
            }
        }
    }
}

impl<Owner, T> MatcherSessionService<'_, Owner, T>
where
    Owner: MatcherServicePort,
    T: SyntaxTreeServicePort,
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
            return self.step_cand(
                axis,
                Cand::Node {
                    node: target.frame.node,
                    facts: anc_facts,
                    fi: UNRESOLVED_FI,
                },
            );
        }
        let saved_base = axis.run.step.base_ancestors;
        let saved_counts_pos = self.state.save_anc_counts();
        let tail_start = Count(self.state.anc_save.len());
        let tail_len = axis
            .run
            .step
            .extra_ancestors
            .len()
            .saturating_sub(target.next_extra_len.0);
        let mut prep_res: Result<(), WalkError> = Ok(());
        if tail_len > 0 {
            if let Some(tail) = axis.run.step.extra_ancestors.get(target.next_extra_len.0..) {
                self.state.anc_save.extend_from_slice(tail);
                prep_res = anc_counts::anc_counts_sub_slice(
                    &mut self.state.anc_query_counts,
                    axis.run.anc_count_queries,
                    tail,
                );
            }
            axis.run
                .step
                .extra_ancestors
                .truncate(target.next_extra_len.0);
        }
        if prep_res.is_ok()
            && let Some(removed_base) = saved_base.get(target.next_base_len.0..)
        {
            prep_res = anc_counts::anc_counts_sub_slice(
                &mut self.state.anc_query_counts,
                axis.run.anc_count_queries,
                removed_base,
            );
        }
        axis.sess.anc_delta = AncDelta::Truncated {
            saved_base_len: Count(saved_base.len()),
            ne: target.next_extra_len,
            tail_start,
            tail_len: Count(tail_len),
        };
        let step_out = match prep_res {
            Ok(()) => match saved_base.get(..target.next_base_len.0) {
                Some(new_base) => {
                    axis.run.step.base_ancestors = new_base;
                    self.step_cand(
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
        let restore_res = self.state.restore_anc_counts(saved_counts_pos);
        axis.run.step.base_ancestors = saved_base;
        let tail_restore = if tail_len > 0 {
            let tail_end = tail_start.0.checked_add(tail_len).ok_or(WalkError::Library);
            let copy_res = match tail_end.and_then(|end| {
                self.state
                    .anc_save
                    .get(tail_start.0..end)
                    .ok_or(WalkError::Library)
            }) {
                Ok(restored) => {
                    axis.run.step.extra_ancestors.extend_from_slice(restored);
                    Ok(())
                }
                Err(err) => Err(err),
            };
            self.state.truncate_anc_save(tail_start);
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
        let anc_facts = self.tree.node(frame.node);
        let memo_key = EdgeNodeKey {
            edge: query.memo_id,
            node: NodeIdentity {
                start: anc_facts.span.start,
                end: anc_facts.span.end,
                kind: frame.kind,
            },
        };
        let cached = self
            .state
            .anc_probe_memo
            .get(&memo_key)
            .copied()
            .filter(|entry| {
                self.state.memo_node_matches(entry.node_idx, frame.node) == Flag::Raised
            });
        if let Some(entry) = cached {
            if entry.outcome == Flag::Raised {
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
        let outcome = if matches!(res, AxisStep::Done | AxisStep::Abort) {
            Flag::Raised
        } else {
            Flag::Lowered
        };
        self.state.maybe_evict_memos();
        let node_idx = self.state.intern_memo_node(frame.node)?;
        let entry = MemoProbeEntry { node_idx, outcome };
        *self.state.anc_probe_memo.entry(memo_key).or_insert(entry) = entry;
        Ok(res)
    }

    /// Record visited ancestor-chain entries into `anc_chain_memo` and unwind `anc_chain_scratch`.
    fn commit_anc_chain_memo(
        &mut self,
        scratch_base: Count,
        query: &AncAxisQuery<'_>,
        result: AncChainWalkResult,
    ) -> Result<(), WalkError> {
        let scratch_end = self.state.anc_chain_scratch.len();
        for idx in (scratch_base.0..scratch_end).rev() {
            if let Some(&visited) = self.state.anc_chain_scratch.get(idx) {
                self.state.maybe_evict_memos();
                let memo_key = EdgeNodeKey {
                    edge: query.memo_id,
                    node: visited.id,
                };
                let node_idx = self.state.intern_memo_node(visited.node)?;
                let entry = MemoProbeEntry {
                    node_idx,
                    outcome: result.matched,
                };
                *self.state.anc_chain_memo.entry(memo_key).or_insert(entry) = entry;
            }
        }
        self.state.truncate_anc_chain_scratch(scratch_base);
        Ok(())
    }

    /// Execute a memoized `Ancestor` or `Nearest` probe with O(D) amortized chain memoization.
    fn exec_anc_chain_memoized(
        &mut self,
        axis: &mut AxisEval<'_, '_, '_, T::Node>,
        token_owner: TokenOwnerFrame<T::Node>,
        total: Count,
        query: &AncAxisQuery<'_>,
    ) -> Result<AxisStep, WalkError> {
        let scratch_base = Count(self.state.anc_chain_scratch.len());
        let mut outcome = Ok(AncChainWalkResult {
            matched: Flag::Lowered,
            step: AxisStep::More,
        });
        for step_idx in 0..total.0 {
            let AncStepTarget::Frame(target) = anc_frame_at(
                token_owner,
                axis.run.step.extra_ancestors,
                axis.run.step.base_ancestors,
                Count(step_idx),
            ) else {
                break;
            };
            let frame = target.frame;
            let anc_facts = self.tree.node(frame.node);
            let id = NodeIdentity {
                start: anc_facts.span.start,
                end: anc_facts.span.end,
                kind: frame.kind,
            };
            let memo_key = EdgeNodeKey {
                edge: query.memo_id,
                node: id,
            };
            if let Some(entry) = self
                .state
                .anc_chain_memo
                .get(&memo_key)
                .copied()
                .filter(|entry| {
                    self.state.memo_node_matches(entry.node_idx, frame.node) == Flag::Raised
                })
            {
                let step = if entry.outcome == Flag::Raised {
                    axis.sess.cand_count.0 += 1;
                    if axis.sess.exec() == AxisExec::ProbeAbsent {
                        AxisStep::Abort
                    } else {
                        AxisStep::Done
                    }
                } else {
                    AxisStep::More
                };
                outcome = Ok(AncChainWalkResult {
                    matched: entry.outcome,
                    step,
                });
                break;
            }
            self.state.anc_chain_scratch.push(AncChainEntry {
                id,
                node: frame.node,
            });
            if local::stops_contain(query.stops, frame.kind) == Flag::Raised {
                break;
            }
            if local::kind_spec_matches(query.kinds, frame.kind) == Flag::Raised {
                match self.eval_anc_candidate_with_facts(axis, target, anc_facts, query.anc) {
                    Ok(AxisStep::More) => {
                        if query.mode == AncMode::Nearest {
                            break;
                        }
                    }
                    Ok(step) => {
                        outcome = Ok(AncChainWalkResult {
                            matched: Flag::Raised,
                            step,
                        });
                        break;
                    }
                    Err(err) => {
                        outcome = Err(err);
                        break;
                    }
                }
            }
        }
        match outcome {
            Ok(result) => {
                self.commit_anc_chain_memo(scratch_base, query, result)?;
                Ok(result.step)
            }
            Err(err) => {
                self.state.truncate_anc_chain_scratch(scratch_base);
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
        let total = Count(extra_owner + extra_len + base_len);
        let memo_active = query.memo_id.0 != 0
            && self.state.key_stack.is_empty()
            && matches!(
                axis.sess.exec(),
                AxisExec::ProbeExists | AxisExec::ProbeAbsent
            );
        if memo_active && matches!(query.mode, AncMode::Ancestor | AncMode::Nearest) {
            let step_res = self.exec_anc_chain_memoized(axis, token_owner, total, &query)?;
            return self.finish_axis(axis, step_res);
        }
        let mut step_res = AxisStep::More;
        for step_idx in 0..total.0 {
            let AncStepTarget::Frame(target) = anc_frame_at(
                token_owner,
                axis.run.step.extra_ancestors,
                axis.run.step.base_ancestors,
                Count(step_idx),
            ) else {
                break;
            };
            if local::stops_contain(query.stops, target.frame.kind) == Flag::Raised {
                break;
            }
            let kind_hit = local::kind_spec_matches(query.kinds, target.frame.kind);
            if kind_hit == Flag::Raised {
                let res = if memo_active {
                    self.eval_anc_candidate_memoized(axis, target, &query)?
                } else {
                    let anc_facts = self.tree.node(target.frame.node);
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
        self.finish_axis(axis, step_res)
    }
}
