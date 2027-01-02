//! Lazy zero-copy hash-bucket probing and ancestor restoration for `descendant_keyed.rs`.

use super::super::constants::UNRESOLVED_FI;
use super::super::interface::MatcherServicePort;
use super::super::schema::{
    ActiveKeyFilter, AncDelta, AxisStep, CachedDescNode, MatchFlow, MatchKeyProbe, NO_ANC_PARENT,
    PeekDescIdx, PreorderPos, WorkSteps,
};
use super::super::types::{AxisEval, Cand, DescKeyedPlan, DescProbeCursor, DescProbeState};
use super::{MatcherSessionService, StepOut, anc_counts};
use crate::direct_match::concepts::vm_ir::schema::{AncScope, DescAncDepth};
use crate::direct_match::concepts::vm_ops::schema::DescAxisData;
use crate::direct_walk::schema::AncestorFrame;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_tree::interface::SyntaxTreeServicePort;
use ryo_language::{Count, Flag};

impl<Owner, T> MatcherSessionService<'_, Owner, T>
where
    Owner: MatcherServicePort,
    T: SyntaxTreeServicePort,
{
    /// Reconstruct up to `anc_depth` parent-linked ancestor frames from `owner_enter` (inclusive)
    /// down to `parent(cand_node)` into `axis.run.step.extra_ancestors`.
    fn push_cand_ancestors(
        &mut self,
        axis: &mut AxisEval<'_, '_, '_, T::Node>,
        cur_dslot: Count,
        owner_enter: PreorderPos,
        cand_node: CachedDescNode<T::Node>,
        anc_depth: DescAncDepth,
    ) -> Result<(), WalkError> {
        let remaining_limit = match anc_depth {
            DescAncDepth::None => return Ok(()),
            DescAncDepth::Bounded(limit) => usize::from(limit),
            DescAncDepth::Full => usize::MAX,
        };
        if cand_node.anc_head == NO_ANC_PARENT || remaining_limit == 0 {
            return Ok(());
        }
        let start_len = axis.run.step.extra_ancestors.len();
        let mut head = cand_node.anc_head;
        for _ in 0..remaining_limit {
            if head == NO_ANC_PARENT {
                break;
            }
            let Ok(idx) = usize::try_from(head.0) else {
                return Err(WalkError::Library);
            };
            let idx_slot = self
                .state
                .desc_index
                .slots
                .get(cur_dslot.0)
                .ok_or(WalkError::Library)?;
            let entry = idx_slot
                .anc_pool
                .get(idx)
                .copied()
                .ok_or(WalkError::Library)?;
            let Ok(oidx) = usize::try_from(entry.owner_idx.0) else {
                return Err(WalkError::Library);
            };
            let owner = idx_slot
                .owners
                .get(oidx)
                .copied()
                .ok_or(WalkError::Library)?;
            if owner.enter < owner_enter {
                break;
            }
            axis.run.step.extra_ancestors.push(AncestorFrame {
                node: owner.node,
                kind: owner.kind,
            });
            self.state.desc_index.anc_walk_steps =
                WorkSteps(self.state.desc_index.anc_walk_steps.0.saturating_add(1));
            if owner.enter == owner_enter {
                break;
            }
            head = entry.parent;
        }
        if let Some(pushed) = axis.run.step.extra_ancestors.get_mut(start_len..) {
            pushed.reverse();
        }
        Ok(())
    }

    /// Fetch metadata, filter span bounds, and evaluate one candidate popped from `cursor`.
    fn eval_one_desc_keyed_cand(
        &mut self,
        axis: &mut AxisEval<'_, '_, '_, T::Node>,
        probe: DescProbeState,
        spec: &DescAxisData,
        plan: &DescKeyedPlan<T::Node>,
        cand_idx: Count,
        saved_extra_len: Count,
    ) -> Result<AxisStep, WalkError> {
        let cand_meta = self
            .state
            .desc_index
            .slots
            .get(probe.dslot.0)
            .ok_or(WalkError::Library)?
            .cands
            .get(cand_idx.0)
            .copied()
            .ok_or(WalkError::Library)?;
        self.state.desc_index.probe_visits =
            WorkSteps(self.state.desc_index.probe_visits.0.saturating_add(1));
        self.state.desc_index.probe_work_steps =
            WorkSteps(self.state.desc_index.probe_work_steps.0.saturating_add(1));
        if cand_meta.start < plan.min_end_req || cand_meta.start > plan.max_start_allowed {
            return Ok(AxisStep::More);
        }
        if spec.anc == AncScope::Track {
            self.push_cand_ancestors(
                axis,
                probe.dslot,
                probe.owner_enter,
                cand_meta,
                spec.anc_depth,
            )?;
        }
        let cand_counts_pos = self.state.save_anc_counts();
        let query_len = axis.run.anc_count_queries.len();
        let apply_res = if query_len == 0 {
            Ok(())
        } else {
            let owner_hi = probe
                .owner_abs_off
                .0
                .checked_add(query_len)
                .ok_or(WalkError::Library)?;
            let cand_lo = cand_idx
                .0
                .checked_mul(query_len)
                .ok_or(WalkError::Library)?;
            let cand_hi = cand_lo.checked_add(query_len).ok_or(WalkError::Library)?;
            let idx_slot = self
                .state
                .desc_index
                .slots
                .get(probe.dslot.0)
                .ok_or(WalkError::Library)?;
            let owner_abs = idx_slot
                .owner_abs_anc_counts
                .get(probe.owner_abs_off.0..owner_hi)
                .ok_or(WalkError::Library)?;
            let cand_abs = idx_slot
                .cand_abs_anc_counts
                .get(cand_lo..cand_hi)
                .ok_or(WalkError::Library)?;
            anc_counts::anc_counts_add_relative(
                &mut self.state.anc_query_counts,
                cand_abs,
                owner_abs,
            )
        };
        let cand_res = match apply_res {
            Ok(()) => {
                let facts = self.tree.node(cand_meta.node);
                self.step_cand(
                    axis,
                    Cand::Node {
                        node: cand_meta.node,
                        facts,
                        fi: UNRESOLVED_FI,
                    },
                )
            }
            Err(err) => Err(err),
        };
        let restore_res = self.state.restore_anc_counts(cand_counts_pos);
        if spec.anc == AncScope::Track && spec.anc_depth != DescAncDepth::None {
            axis.run.step.extra_ancestors.truncate(saved_extra_len.0);
        }
        let step_res = cand_res?;
        restore_res?;
        Ok(step_res)
    }

    /// Initialize `DescProbeCursor`, push the exact `ActiveKeyFilter`, and arm `anc_delta` for probing.
    fn init_desc_probe_session(
        &mut self,
        axis: &mut AxisEval<'_, '_, '_, T::Node>,
        probe: DescProbeState,
        spec: &DescAxisData,
        plan: &DescKeyedPlan<T::Node>,
    ) -> Result<DescProbeCursor, WalkError> {
        let mut cursor = self.init_desc_cursor(probe, plan)?;
        if cursor.is_empty() == Flag::Raised {
            return Ok(cursor);
        }
        let MatchKeyProbe::Present(wanted) =
            self.eval_key(axis.run.step.source, plan.owner_bound, plan.property)?
        else {
            cursor.mark_empty();
            return Ok(cursor);
        };
        self.state.key_stack.push(ActiveKeyFilter {
            depth: self.state.cont_depth,
            sibling: plan.sibling,
            property: plan.property,
            wanted,
        });
        axis.sess.key_pushed = Flag::Raised;
        if spec.anc == AncScope::Track && spec.anc_depth != DescAncDepth::None {
            axis.sess.anc_delta = AncDelta::Pushed {
                saved_extra_len: Count(axis.run.step.extra_ancestors.len()),
            };
        }
        Ok(cursor)
    }

    /// Lazily iterate matching hash-bucket descendant candidates in ascending grammar preorder.
    pub(super) fn eval_desc_keyed_lazy_fwd(
        &mut self,
        axis: &mut AxisEval<'_, '_, '_, T::Node>,
        probe: DescProbeState,
        spec: &DescAxisData,
        plan: &DescKeyedPlan<T::Node>,
    ) -> Result<MatchFlow, WalkError> {
        let saved_extra_len = Count(axis.run.step.extra_ancestors.len());
        let mut cursor = self.init_desc_probe_session(axis, probe, spec, plan)?;
        let mut step_res = AxisStep::More;
        while cursor.is_empty() == Flag::Lowered {
            let slot_stale = self
                .state
                .desc_index
                .slots
                .get(probe.dslot.0)
                .is_none_or(|slot| slot.build_gen != probe.expected_gen);
            if slot_stale {
                return Err(WalkError::Library);
            }
            let StepOut {
                value: popped,
                steps,
            } = cursor.pop_next_fwd(&self.state.desc_index)?;
            self.state.desc_index.probe_work_steps = WorkSteps(
                self.state
                    .desc_index
                    .probe_work_steps
                    .0
                    .saturating_add(steps.0),
            );
            let PeekDescIdx::Some(cand_idx) = popped else {
                break;
            };
            step_res =
                self.eval_one_desc_keyed_cand(axis, probe, spec, plan, cand_idx, saved_extra_len)?;
            if step_res != AxisStep::More {
                break;
            }
        }
        self.finish_axis(axis, step_res)
    }

    /// Lazily iterate matching hash-bucket descendant candidates in descending (`CollectLast`) preorder.
    pub(super) fn eval_desc_keyed_lazy_rev(
        &mut self,
        axis: &mut AxisEval<'_, '_, '_, T::Node>,
        probe: DescProbeState,
        spec: &DescAxisData,
        plan: &DescKeyedPlan<T::Node>,
    ) -> Result<MatchFlow, WalkError> {
        let saved_extra_len = Count(axis.run.step.extra_ancestors.len());
        let mut cursor = self.init_desc_probe_session(axis, probe, spec, plan)?;
        let mut step_res = AxisStep::More;
        while cursor.is_empty() == Flag::Lowered {
            let slot_stale = self
                .state
                .desc_index
                .slots
                .get(probe.dslot.0)
                .is_none_or(|slot| slot.build_gen != probe.expected_gen);
            if slot_stale {
                return Err(WalkError::Library);
            }
            let StepOut {
                value: popped,
                steps,
            } = cursor.pop_next_rev(&self.state.desc_index)?;
            self.state.desc_index.probe_work_steps = WorkSteps(
                self.state
                    .desc_index
                    .probe_work_steps
                    .0
                    .saturating_add(steps.0),
            );
            let PeekDescIdx::Some(cand_idx) = popped else {
                break;
            };
            step_res =
                self.eval_one_desc_keyed_cand(axis, probe, spec, plan, cand_idx, saved_extra_len)?;
            if step_res != AxisStep::More || axis.sess.has_hit() == Flag::Raised {
                break;
            }
        }
        self.finish_axis(axis, step_res)
    }
}
