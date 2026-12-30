//! Geometric upward shard escalation for reverse-order (nearest-first) ancestor discovery (R6.10).

use super::super::interface::MatcherServicePort;
use super::super::schema::{RootNode, StopScopeKey, TreeDepth};
use super::super::types::{AxisEval, DescKeyedEntry, DescKeyedPlan, DescPlanInit};
use super::{
    AncAt, BuildIndexReq, EscalatedBuildOut, EscalationTarget, MatcherSessionService, ShardLookup,
    TrimmedAncestors, anc_counts, descendant_keyed_euler, local,
};
use crate::direct_match::concepts::vm_ir::schema::{AxisExec, SibKeyMode};
use crate::direct_match::concepts::vm_ops::schema::DescAxisData;
use crate::direct_walk::schema::AncestorFrame;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_tree::interface::SyntaxTreeServicePort;
use ryo_language::walk::concepts::syntax_tree::schema::NodeFacts;
use ryo_language::{Count, Flag};

/// Compute the maximum valid upward escalation `actual_jump <= desired_jump` staying inside `scope` and `skip_mask`.
pub(super) fn clamp_escalation_jump<Node>(
    base_ancestors: &[AncestorFrame<Node>],
    extra_ancestors: &[AncestorFrame<Node>],
    spec: &DescAxisData,
    scope: StopScopeKey,
    desired_jump: Count,
) -> Count
where
    Node: Copy,
{
    if desired_jump.0 == 0 {
        return Count(0);
    }
    let total = base_ancestors.len().saturating_add(extra_ancestors.len());
    let limit = desired_jump.0.min(total);
    let mut actual = 0_usize;
    for step in 1..=limit {
        let depth = total - step;
        let AncAt::Frame(frame) =
            descendant_keyed_euler::ancestor_at(base_ancestors, extra_ancestors, Count(depth))
        else {
            break;
        };
        if spec.skip_mask[frame.kind] == Flag::Raised {
            break;
        }
        if scope != StopScopeKey::WholeFile
            && local::stops_contain(&spec.stops, frame.kind) == Flag::Raised
        {
            break;
        }
        actual = step;
    }
    Count(actual)
}

impl<Owner, T> MatcherSessionService<'_, Owner, T>
where
    Owner: MatcherServicePort,
    T: SyntaxTreeServicePort,
{
    /// Decode `spec.key_mode` and resolve the bound probe-side owner slot.
    pub(super) fn decode_desc_plan(
        &self,
        entry: DescKeyedEntry<T::Node>,
        spec: &DescAxisData,
        exec: AxisExec,
    ) -> Result<DescPlanInit<T::Node>, WalkError> {
        let (sibling, owner_slot, property, key_is_root) = match spec.key_mode {
            SibKeyMode::KeyedRoot {
                sibling,
                owner,
                property,
                ..
            } => (sibling, owner, property, Flag::Raised),
            SibKeyMode::KeyedNested {
                sibling,
                owner,
                property,
                ..
            } => (sibling, owner, property, Flag::Lowered),
            SibKeyMode::Unkeyed => return Err(WalkError::Library),
        };
        let Some(owner_bound) = self
            .state
            .slots
            .as_slice()
            .iter()
            .rev()
            .find(|bound| bound.slot == owner_slot)
            .copied()
        else {
            return Ok(DescPlanInit::Empty);
        };
        let reverse_last = if exec == AxisExec::CollectLast {
            Flag::Raised
        } else {
            Flag::Lowered
        };
        Ok(DescPlanInit::Ready(DescKeyedPlan {
            sibling,
            owner_bound,
            property,
            key_is_root,
            reverse_last,
            min_end_req: entry.min_end_req,
            max_start_allowed: entry.max_start_allowed,
        }))
    }

    /// Trim `base_ancestors`, `extra_ancestors`, and `anc_query_counts` down to `target_depth`.
    fn trim_ancestors<'anc>(
        &mut self,
        axis: &mut AxisEval<'_, '_, 'anc, T::Node>,
        target_depth: Count,
    ) -> Result<TrimmedAncestors<'anc, T::Node>, WalkError> {
        let saved_base = axis.run.step.base_ancestors;
        let saved_extra_len = axis.run.step.extra_ancestors.len();
        let new_base_len = target_depth.0.min(saved_base.len());
        let new_extra_len = target_depth.0.saturating_sub(saved_base.len());
        let saved_counts_pos = self.state.save_anc_counts();
        let tail_start = Count(self.state.anc_save.len());
        let tail_len = Count(saved_extra_len.saturating_sub(new_extra_len));
        if tail_len.0 > 0 {
            let tail = axis
                .run
                .step
                .extra_ancestors
                .get(new_extra_len..)
                .ok_or(WalkError::Library)?;
            self.state.anc_save.extend_from_slice(tail);
            if let Err(err) = anc_counts::anc_counts_sub_slice(
                &mut self.state.anc_query_counts,
                axis.run.anc_count_queries,
                tail,
            ) {
                self.state.truncate_anc_save(tail_start);
                self.state.restore_anc_counts(saved_counts_pos)?;
                return Err(err);
            }
            axis.run.step.extra_ancestors.truncate(new_extra_len);
        }
        if new_base_len < saved_base.len() {
            let removed_base = saved_base.get(new_base_len..).ok_or(WalkError::Library)?;
            if let Err(err) = anc_counts::anc_counts_sub_slice(
                &mut self.state.anc_query_counts,
                axis.run.anc_count_queries,
                removed_base,
            ) {
                let trim = TrimmedAncestors {
                    saved_base,
                    tail_start,
                    tail_len,
                    saved_counts_pos,
                };
                self.restore_ancestors(axis, trim)?;
                return Err(err);
            }
        }
        axis.run.step.base_ancestors = saved_base.get(..new_base_len).ok_or(WalkError::Library)?;
        Ok(TrimmedAncestors {
            saved_base,
            tail_start,
            tail_len,
            saved_counts_pos,
        })
    }

    /// Restore `base_ancestors`, `extra_ancestors`, and `anc_query_counts` after an escalated build.
    fn restore_ancestors<'anc>(
        &mut self,
        axis: &mut AxisEval<'_, '_, 'anc, T::Node>,
        trim: TrimmedAncestors<'anc, T::Node>,
    ) -> Result<(), WalkError> {
        axis.run.step.base_ancestors = trim.saved_base;
        let tail_restore = if trim.tail_len.0 > 0 {
            let tail_end = trim
                .tail_start
                .0
                .checked_add(trim.tail_len.0)
                .ok_or(WalkError::Library);
            let copy_res = match tail_end.and_then(|end| {
                self.state
                    .anc_save
                    .get(trim.tail_start.0..end)
                    .ok_or(WalkError::Library)
            }) {
                Ok(restored) => {
                    axis.run.step.extra_ancestors.extend_from_slice(restored);
                    Ok(())
                }
                Err(err) => Err(err),
            };
            self.state.truncate_anc_save(trim.tail_start);
            copy_res
        } else {
            Ok(())
        };
        let restore_counts = self.state.restore_anc_counts(trim.saved_counts_pos);
        tail_restore?;
        restore_counts
    }

    /// Allocate and sweep an escalated shard at `build_node` under trimmed ancestors.
    fn alloc_and_build_escalated_shard(
        &mut self,
        axis: &mut AxisEval<'_, '_, '_, T::Node>,
        build_node: T::Node,
        build_facts: NodeFacts,
        parent_node: RootNode<T::Node>,
        target_depth: TreeDepth,
        target: EscalationTarget,
        spec: &DescAxisData,
        plan: &DescKeyedPlan<T::Node>,
    ) -> Result<EscalatedBuildOut, WalkError> {
        let alloc = self.state.desc_index.alloc_shard(
            spec.edge_id,
            target.scope,
            build_node,
            build_facts,
            target_depth,
            parent_node,
            target.expansion_exp,
        )?;
        let build_gen = self.build_desc_index(
            axis,
            BuildIndexReq {
                dslot: alloc.dslot,
                edge_idx: alloc.edge_idx,
                root_depth: target_depth,
                scope: target.scope,
                owner_node: build_node,
                owner_facts: build_facts,
            },
            spec,
            plan,
        )?;
        Ok(EscalatedBuildOut {
            dslot: alloc.dslot,
            build_gen,
        })
    }

    /// Build a shard at an escalated ancestor `target.actual_jump > 0` levels above `entry.owner_node`
    /// while temporarily adjusting `base_ancestors`, `extra_ancestors`, and `anc_query_counts`.
    pub(super) fn build_escalated_shard(
        &mut self,
        axis: &mut AxisEval<'_, '_, '_, T::Node>,
        entry: DescKeyedEntry<T::Node>,
        spec: &DescAxisData,
        plan: &DescKeyedPlan<T::Node>,
        target: EscalationTarget,
    ) -> Result<ShardLookup, WalkError> {
        let total_anc = axis
            .run
            .step
            .base_ancestors
            .len()
            .saturating_add(axis.run.step.extra_ancestors.len());
        let target_depth = total_anc
            .checked_sub(target.actual_jump.0)
            .ok_or(WalkError::Library)?;
        let AncAt::Frame(build_frame) = descendant_keyed_euler::ancestor_at(
            axis.run.step.base_ancestors,
            axis.run.step.extra_ancestors,
            Count(target_depth),
        ) else {
            return Err(WalkError::Library);
        };
        let build_facts = self.tree.node(build_frame.node);
        let parent_node = if target_depth > 0 {
            match descendant_keyed_euler::ancestor_at(
                axis.run.step.base_ancestors,
                axis.run.step.extra_ancestors,
                Count(target_depth - 1),
            ) {
                AncAt::Frame(par) => RootNode::Bound(par.node),
                AncAt::Absent => return Err(WalkError::Library),
            }
        } else {
            RootNode::Unset
        };
        let Ok(target_depth_raw) = u32::try_from(target_depth) else {
            return Err(WalkError::Library);
        };
        let trim = self.trim_ancestors(axis, Count(target_depth))?;
        let build_res = self.alloc_and_build_escalated_shard(
            axis,
            build_frame.node,
            build_facts,
            parent_node,
            TreeDepth(target_depth_raw),
            target,
            spec,
            plan,
        );
        let restore_res = self.restore_ancestors(axis, trim);
        let built = build_res?;
        restore_res?;
        let Ok(owner_depth_raw) = u32::try_from(total_anc) else {
            return Err(WalkError::Library);
        };
        self.state.desc_index.member_shard_lookup(
            built.dslot,
            built.build_gen,
            entry.owner_node,
            entry.owner_facts,
            TreeDepth(owner_depth_raw),
        )
    }
}
