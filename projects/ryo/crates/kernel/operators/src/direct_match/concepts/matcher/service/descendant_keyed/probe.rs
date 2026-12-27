//! Lazy zero-copy hash-bucket probing and ancestor restoration for `descendant_keyed.rs`.

mod cursor;

use self::cursor::PeekDescIdx;
pub(super) use self::cursor::{DescBucketOrder, ForwardDescScan, ReverseDescScan};
use super::super::super::constants::UNRESOLVED_FI;
use super::super::super::interface::MatcherServicePort;
use super::super::super::types::{
    ActiveKeyFilter, AncDelta, AxisEval, AxisStep, CachedDescNode, Cand, MatchFlow, MatchKeyProbe,
    NO_ANC_PARENT,
};
use super::super::{MatcherSessionService, cache, keyed_extract};
use super::{DescKeyedPlan, DescProbeState};
use crate::direct_match::concepts::vm_ir::ops::DescAxisData;
use crate::direct_match::concepts::vm_ir::schema::{AncScope, DescAncDepth};
use crate::direct_walk::schema::AncestorFrame;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_tree::interface::SyntaxTreeServicePort;
use ryo_language::{Count, Flag};

/// Borrowed execution stage for `descendant_keyed/probe.rs`.
pub(super) struct DescProbeStage<'m, S> {
    /// Borrowed matcher session service.
    pub(super) svc: &'m mut S,
}

impl<Owner, T> DescProbeStage<'_, MatcherSessionService<'_, Owner, T>>
where
    Owner: MatcherServicePort,
    T: SyntaxTreeServicePort,
{
    /// Reconstruct up to `anc_depth` parent-linked ancestor frames from `owner_enter` (inclusive)
    /// down to `parent(cand_node)` into `axis.run.step.extra_ancestors`.
    fn push_cand_ancestors(
        &mut self,
        axis: &mut AxisEval<'_, '_, '_, T::Node>,
        cur_dslot: usize,
        owner_enter: u32,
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
            let idx = usize::try_from(head).ok().ok_or(WalkError::Library)?;
            let idx_slot = self
                .svc
                .state
                .desc_index
                .slots
                .get(cur_dslot)
                .ok_or(WalkError::Library)?;
            let entry = idx_slot
                .anc_pool
                .get(idx)
                .copied()
                .ok_or(WalkError::Library)?;
            let oidx = usize::try_from(entry.owner_idx)
                .ok()
                .ok_or(WalkError::Library)?;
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
            self.svc.state.desc_index.anc_walk_steps =
                self.svc.state.desc_index.anc_walk_steps.saturating_add(1);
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

    /// Evaluate one candidate node popped from `cursor` with ancestor & count restoration guarantees.
    fn eval_one_desc_keyed_cand(
        &mut self,
        axis: &mut AxisEval<'_, '_, '_, T::Node>,
        probe: DescProbeState,
        spec: &DescAxisData,
        cand_idx: Count,
        cand_meta: CachedDescNode<T::Node>,
        saved_extra_len: usize,
    ) -> Result<AxisStep, WalkError> {
        if spec.anc == AncScope::Track {
            self.push_cand_ancestors(
                axis,
                probe.dslot,
                probe.owner_enter,
                cand_meta,
                spec.anc_depth,
            )?;
        }
        let cand_counts_pos = self.svc.state.save_anc_counts();
        let query_len = axis.run.anc_count_queries.len();
        let apply_res = if query_len == 0 {
            Ok(())
        } else {
            let owner_hi = probe
                .owner_abs_off
                .checked_add(query_len)
                .ok_or(WalkError::Library)?;
            let cand_lo = cand_idx
                .0
                .checked_mul(query_len)
                .ok_or(WalkError::Library)?;
            let cand_hi = cand_lo.checked_add(query_len).ok_or(WalkError::Library)?;
            let idx_slot = self
                .svc
                .state
                .desc_index
                .slots
                .get(probe.dslot)
                .ok_or(WalkError::Library)?;
            let owner_abs = idx_slot
                .owner_abs_anc_counts
                .get(probe.owner_abs_off..owner_hi)
                .ok_or(WalkError::Library)?;
            let cand_abs = idx_slot
                .cand_abs_anc_counts
                .get(cand_lo..cand_hi)
                .ok_or(WalkError::Library)?;
            cache::anc_counts_add_relative(
                &mut self.svc.state.anc_query_counts,
                cand_abs,
                owner_abs,
            )
        };
        let cand_res = match apply_res {
            Ok(()) => {
                let facts = self.svc.tree.node(cand_meta.node);
                super::super::session::SessionStage { svc: self.svc }.step_cand(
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
        let restore_res = self.svc.state.restore_anc_counts(cand_counts_pos);
        if spec.anc == AncScope::Track && spec.anc_depth != DescAncDepth::None {
            axis.run.step.extra_ancestors.truncate(saved_extra_len);
        }
        let step_res = cand_res?;
        restore_res?;
        Ok(step_res)
    }

    /// Lazily iterate matching hash-bucket descendant candidates under static scan order `O`.
    pub(super) fn eval_desc_keyed_lazy_with<O>(
        &mut self,
        axis: &mut AxisEval<'_, '_, '_, T::Node>,
        probe: DescProbeState,
        spec: &DescAxisData,
        plan: &DescKeyedPlan<T::Node>,
    ) -> Result<MatchFlow, WalkError>
    where
        O: DescBucketOrder,
    {
        let mut cursor = cursor::DescCursorStage { svc: self.svc }.init_desc_cursor(probe, plan)?;
        if cursor.is_empty() == Flag::Raised {
            cursor::DescCursorStage { svc: self.svc }.release_cursor_scratch(&cursor);
            return super::super::session::SessionStage { svc: self.svc }
                .finish_axis(axis, AxisStep::More);
        }
        let wanted = match keyed_extract::eval_key(
            self.svc,
            axis.run.step.source,
            plan.owner_bound,
            plan.property,
        ) {
            Ok(MatchKeyProbe::Present(val)) => val,
            Ok(MatchKeyProbe::Absent) => {
                cursor::DescCursorStage { svc: self.svc }.release_cursor_scratch(&cursor);
                return super::super::session::SessionStage { svc: self.svc }
                    .finish_axis(axis, AxisStep::More);
            }
            Err(err) => {
                cursor::DescCursorStage { svc: self.svc }.release_cursor_scratch(&cursor);
                return Err(err);
            }
        };
        self.svc.state.key_stack.push(ActiveKeyFilter {
            depth: self.svc.state.cont_depth,
            sibling: plan.sibling,
            property: plan.property,
            wanted,
        });
        axis.sess.key_pushed = Flag::Raised;
        let saved_extra_len = axis.run.step.extra_ancestors.len();
        if spec.anc == AncScope::Track && spec.anc_depth != DescAncDepth::None {
            axis.sess.anc_delta = AncDelta::Pushed {
                saved_extra_len: Count(saved_extra_len),
            };
        }
        let loop_res = (|| -> Result<AxisStep, WalkError> {
            let mut step_res = AxisStep::More;
            while cursor.is_empty() == Flag::Lowered {
                let slot_stale = self
                    .svc
                    .state
                    .desc_index
                    .slots
                    .get(probe.dslot)
                    .is_none_or(|slot| slot.build_gen != probe.expected_gen);
                if slot_stale {
                    return Err(WalkError::Library);
                }
                let PeekDescIdx::Some(cand_idx) =
                    cursor.pop_next::<O, _, _>(self.svc, probe.dslot, probe.owner_region)?
                else {
                    break;
                };
                let cand_meta = self
                    .svc
                    .state
                    .desc_index
                    .slots
                    .get(probe.dslot)
                    .ok_or(WalkError::Library)?
                    .cands
                    .get(cand_idx.0)
                    .copied()
                    .ok_or(WalkError::Library)?;
                self.svc.state.desc_index.probe_visits =
                    self.svc.state.desc_index.probe_visits.saturating_add(1);
                if cand_meta.start < plan.min_end_req || cand_meta.start > plan.max_start_allowed {
                    continue;
                }
                step_res = self.eval_one_desc_keyed_cand(
                    axis,
                    probe,
                    spec,
                    cand_idx,
                    cand_meta,
                    saved_extra_len,
                )?;
                if step_res != AxisStep::More
                    || (plan.reverse_last == Flag::Raised && axis.sess.has_hit() == Flag::Raised)
                {
                    break;
                }
            }
            Ok(step_res)
        })();
        cursor::DescCursorStage { svc: self.svc }.release_cursor_scratch(&cursor);
        let step_res = loop_res?;
        super::super::session::SessionStage { svc: self.svc }.finish_axis(axis, step_res)
    }
}
