//! Geometric upward shard escalation for reverse-order (nearest-first) ancestor discovery (R6.10).

use super::super::super::interface::MatcherServicePort;
use super::super::super::types::{AxisEval, CandMatSpec, HashedKey, RootNode, StopScopeKey};
use super::super::descendant_keyed_index::ShardLookup;
use super::super::{MatcherSessionService, cache, descendant};
use super::{BuildIndexReq, DescendantKeyedStage, euler, shards};
use crate::direct_match::concepts::vm_ir::ops::DescAxisData;
use crate::direct_match::concepts::vm_ir::schema::{AxisExec, SibKeyMode};
use crate::direct_match::schema::BoundSlot;
use crate::direct_match::schema::MatcherObserver;
use crate::direct_walk::schema::AncestorFrame;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_tree::interface::SyntaxTreeServicePort;
use ryo_language::walk::concepts::syntax_tree::schema::NodeFacts;
use ryo_language::{Count, Flag};
use ryo_plan::pattern_plan::types::MatchProperty;

/// Entrypoint owner node and resolved byte-offset bounds for `exec_desc_keyed`.
#[derive(Clone, Copy)]
pub(in super::super) struct DescKeyedEntry<Node> {
    /// Subtree root AST node owning the descendant query.
    pub(in super::super) owner_node: Node,
    /// Cached facts of `owner_node`.
    pub(in super::super) owner_facts: NodeFacts,
    /// Minimum allowed `span.start` byte offset for probe filtering.
    pub(in super::super) min_end_req: u32,
    /// Maximum allowed `span.start` byte offset for probe filtering.
    pub(in super::super) max_start_allowed: u32,
}

/// Decoded keyed-descendant execution parameters unpacked from `SibKeyMode` and owner context.
pub(in super::super) struct DescKeyedPlan<Node> {
    /// Capture slot ordinal inside the descendant sub-program supplying the build-side key.
    pub(in super::super) sibling: Count,
    /// Bound outer capture slot supplying the probe-side key.
    pub(in super::super) owner_bound: BoundSlot<Node>,
    /// Shared indexed property used for hash bucketing and exact verification.
    pub(in super::super) property: MatchProperty,
    /// Raised for `KeyedRoot`, lowered for `KeyedNested`.
    pub(in super::super) key_is_root: Flag,
    /// Raised for reverse-order `CollectLast` bucket iteration.
    pub(in super::super) reverse_last: Flag,
    /// Minimum allowed `span.start` byte offset for probe filtering.
    pub(in super::super) min_end_req: u32,
    /// Maximum allowed `span.start` byte offset for probe filtering.
    pub(in super::super) max_start_allowed: u32,
}

/// Active descendant hash-index probe metadata bundled for lazy bucket iteration.
#[derive(Clone, Copy)]
pub(super) struct DescProbeState {
    /// Selected slot index in `DescKeyCache::slots`.
    pub(super) dslot: usize,
    /// Expected monotonic build generation of `DescKeyCache::slots[dslot]`.
    pub(super) expected_gen: u64,
    /// Probe-side hashed key computed from the owner slot.
    pub(super) wanted_hash: HashedKey,
    /// Shard-local preorder `enter` ordinal of `owner_node`.
    pub(super) owner_enter: u32,
    /// Exclusive shard-local preorder `exit` ordinal of `owner_node`.
    pub(super) owner_exit: u32,
    /// Active stop region applicable to direct descendants of `owner_node`.
    pub(super) owner_region: u32,
    /// Start offset of `owner_node`'s absolute counts in `owner_abs_anc_counts`.
    pub(super) owner_abs_off: usize,
}

/// Immutable per-build sweep configuration passed to `sweep_subtree_for_desc_index`.
#[derive(Clone, Copy)]
pub(in super::super) struct BuildSweepSpec {
    /// Narrow materialization context shared with `PendingNestedCand`.
    pub(in super::super) mat: CandMatSpec,
    /// Index in `DescKeyCache::edge_lists` for reclaiming superseded inner shards.
    pub(in super::super) edge_idx: usize,
    /// Expected monotonic build generation for `slots[mat.dslot]`.
    pub(in super::super) build_gen: u64,
    /// Tree depth of the shard root (`base_ancestors.len() + extra_ancestors.len()`).
    pub(in super::super) root_depth: u32,
    /// Stop scope under which this shard is registered.
    pub(in super::super) scope: StopScopeKey,
    /// Raised when `extra_ancestors` must be maintained during `KeyedNested` sub-program runs.
    pub(in super::super) track_anc_frames: Flag,
    /// Raised when `spec.stops` is non-empty.
    pub(in super::super) has_stops: Flag,
    /// Base watermark in `build_dfs_stack`.
    pub(in super::super) dfs_base: usize,
    /// Base watermark in `build_links`.
    pub(in super::super) links_base: usize,
    /// Base watermark in `build_multi_heads`.
    pub(in super::super) heads_base: usize,
}

/// Outcome of decoding `spec.key_mode` for keyed descendant execution.
pub(super) enum DescPlanInit<Node> {
    /// Axis cannot produce matches; finish immediately.
    Empty,
    /// Decoded keyed descendant execution plan.
    Ready(DescKeyedPlan<Node>),
}

/// Decode `spec.key_mode` and resolve the bound probe-side owner slot.
pub(super) fn decode_desc_plan<Owner, T, O>(
    session_svc: &MatcherSessionService<'_, Owner, T, O>,
    entry: DescKeyedEntry<T::Node>,
    spec: &DescAxisData,
    exec: AxisExec,
) -> Result<DescPlanInit<T::Node>, WalkError>
where
    Owner: MatcherServicePort,
    T: SyntaxTreeServicePort,
    O: MatcherObserver,
{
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
    let Some(owner_bound) = session_svc
        .state
        .slots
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

/// Compute the maximum valid upward escalation `actual_jump <= desired_jump` staying inside `scope` and `skip_mask`.
pub(super) fn clamp_escalation_jump<Node>(
    base_ancestors: &[AncestorFrame<Node>],
    extra_ancestors: &[AncestorFrame<Node>],
    spec: &DescAxisData,
    scope: StopScopeKey,
    desired_jump: usize,
) -> usize
where
    Node: Copy,
{
    if desired_jump == 0 {
        return 0_usize;
    }
    let total = base_ancestors.len().saturating_add(extra_ancestors.len());
    let limit = desired_jump.min(total);
    let mut actual = 0_usize;
    for step in 1..=limit {
        let depth = total - step;
        let euler::AncAt::Frame(frame) = euler::ancestor_at(base_ancestors, extra_ancestors, depth)
        else {
            break;
        };
        if spec.skip_mask[frame.kind] == Flag::Raised {
            break;
        }
        if scope != StopScopeKey::WholeFile
            && descendant::stops_contain(&spec.stops, frame.kind) == Flag::Raised
        {
            break;
        }
        actual = step;
    }
    actual
}

/// Saved ancestor state trimmed before building an escalated shard and restored afterward.
#[derive(Clone, Copy)]
struct TrimmedAncestors<'a, Node> {
    /// Original `base_ancestors` slice prior to trimming.
    saved_base: &'a [AncestorFrame<Node>],
    /// Start index of saved `extra_ancestors` tail in `anc_save`.
    tail_start: usize,
    /// Number of trimmed `extra_ancestors` frames saved in `anc_save`.
    tail_len: usize,
    /// Saved `anc_query_counts` watermark position.
    saved_counts_pos: Count,
}

/// Scoped geometric upward shard escalator operating on `svc`.
pub(super) struct ShardEscalator<'a, 'b, Owner, T, O>
where
    Owner: MatcherServicePort,
    T: SyntaxTreeServicePort,
    O: MatcherObserver,
{
    /// Borrowed matcher session service.
    pub(super) svc: &'a mut MatcherSessionService<'b, Owner, T, O>,
    /// Stop-scope partition for this shard.
    pub(super) scope: StopScopeKey,
    /// Validated upward jump count (`> 0`).
    pub(super) actual_jump: usize,
    /// Geometric expansion exponent to stamp on the escalated shard.
    pub(super) expansion_exp: u8,
}

impl<Owner, T, O> ShardEscalator<'_, '_, Owner, T, O>
where
    Owner: MatcherServicePort,
    T: SyntaxTreeServicePort,
    O: MatcherObserver,
{
    /// Trim `base_ancestors`, `extra_ancestors`, and `anc_query_counts` down to `target_depth`.
    fn trim_ancestors<'anc>(
        &mut self,
        axis: &mut AxisEval<'_, '_, 'anc, T::Node>,
        target_depth: usize,
    ) -> Result<TrimmedAncestors<'anc, T::Node>, WalkError> {
        let saved_base = axis.run.step.base_ancestors;
        let saved_extra_len = axis.run.step.extra_ancestors.len();
        let new_base_len = target_depth.min(saved_base.len());
        let new_extra_len = target_depth.saturating_sub(saved_base.len());
        let saved_counts_pos = self.svc.state.save_anc_counts();
        let tail_start = self.svc.state.anc_save.len();
        let tail_len = saved_extra_len.saturating_sub(new_extra_len);
        if tail_len > 0 {
            let tail = axis
                .run
                .step
                .extra_ancestors
                .get(new_extra_len..)
                .ok_or(WalkError::Library)?;
            self.svc.state.anc_save.extend_from_slice(tail);
            if let Err(err) = cache::anc_counts_sub_slice(
                &mut self.svc.state.anc_query_counts,
                axis.run.anc_count_queries,
                tail,
            ) {
                self.svc.state.truncate_anc_save(tail_start);
                self.svc.state.restore_anc_counts(saved_counts_pos)?;
                return Err(err);
            }
            axis.run.step.extra_ancestors.truncate(new_extra_len);
        }
        if new_base_len < saved_base.len() {
            let removed_base = saved_base.get(new_base_len..).ok_or(WalkError::Library)?;
            if let Err(err) = cache::anc_counts_sub_slice(
                &mut self.svc.state.anc_query_counts,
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
        let tail_restore = if trim.tail_len > 0 {
            let tail_end = trim
                .tail_start
                .checked_add(trim.tail_len)
                .ok_or(WalkError::Library);
            let copy_res = match tail_end.and_then(|end| {
                self.svc
                    .state
                    .anc_save
                    .get(trim.tail_start..end)
                    .ok_or(WalkError::Library)
            }) {
                Ok(restored) => {
                    axis.run.step.extra_ancestors.extend_from_slice(restored);
                    Ok(())
                }
                Err(err) => Err(err),
            };
            self.svc.state.truncate_anc_save(trim.tail_start);
            copy_res
        } else {
            Ok(())
        };
        let restore_counts = self.svc.state.restore_anc_counts(trim.saved_counts_pos);
        tail_restore?;
        restore_counts
    }

    /// Build a shard at an escalated ancestor `actual_jump > 0` levels above `entry.owner_node`
    /// while temporarily adjusting `base_ancestors`, `extra_ancestors`, and `anc_query_counts`.
    pub(super) fn build_escalated_shard(
        &mut self,
        axis: &mut AxisEval<'_, '_, '_, T::Node>,
        entry: DescKeyedEntry<T::Node>,
        spec: &DescAxisData,
        plan: &DescKeyedPlan<T::Node>,
    ) -> Result<ShardLookup, WalkError> {
        let total_anc = axis
            .run
            .step
            .base_ancestors
            .len()
            .saturating_add(axis.run.step.extra_ancestors.len());
        let target_depth = total_anc
            .checked_sub(self.actual_jump)
            .ok_or(WalkError::Library)?;
        let euler::AncAt::Frame(build_frame) = euler::ancestor_at(
            axis.run.step.base_ancestors,
            axis.run.step.extra_ancestors,
            target_depth,
        ) else {
            return Err(WalkError::Library);
        };
        let build_facts = self.svc.tree.node(build_frame.node);
        let parent_node = if target_depth > 0 {
            match euler::ancestor_at(
                axis.run.step.base_ancestors,
                axis.run.step.extra_ancestors,
                target_depth - 1,
            ) {
                euler::AncAt::Frame(par) => RootNode::Bound(par.node),
                euler::AncAt::Absent => return Err(WalkError::Library),
            }
        } else {
            RootNode::Unset
        };
        let target_depth_u32 = u32::try_from(target_depth).ok().ok_or(WalkError::Library)?;
        let trim = self.trim_ancestors(axis, target_depth)?;
        let build_res = (|| -> Result<(usize, u64), WalkError> {
            let alloc = shards::ShardDirectory {
                cache: &mut self.svc.state.desc_index,
                edge: spec.edge_id,
                scope: self.scope,
            }
            .alloc_shard(
                build_frame.node,
                build_facts,
                target_depth_u32,
                parent_node,
                self.expansion_exp,
            )?;
            let build_gen = DescendantKeyedStage { svc: self.svc }.build_desc_index(
                axis,
                BuildIndexReq {
                    dslot: alloc.dslot,
                    edge_idx: alloc.edge_idx,
                    root_depth: target_depth_u32,
                    scope: self.scope,
                    owner_node: build_frame.node,
                    owner_facts: build_facts,
                },
                spec,
                plan,
            )?;
            Ok((alloc.dslot, build_gen))
        })();
        let restore_res = self.restore_ancestors(axis, trim);
        let (dslot, build_gen) = build_res?;
        restore_res?;
        let owner_depth_u32 = u32::try_from(total_anc).ok().ok_or(WalkError::Library)?;
        shards::ShardDirectory {
            cache: &mut self.svc.state.desc_index,
            edge: spec.edge_id,
            scope: self.scope,
        }
        .member_lookup(
            dslot,
            build_gen,
            entry.owner_node,
            entry.owner_facts,
            owner_depth_u32,
        )
    }
}
