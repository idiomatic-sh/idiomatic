//! Canonical O(1) hash-indexed keyed sibling executor (`eval_keyed`).

use super::super::constants::{SCRATCH_RETAIN_CAP, SIBLING_BUCKETS_RETAIN_CAP};
use super::super::interface::MatcherServicePort;
use super::super::schema::{
    AxisStep, BoundSlotLookup, BuildDepth, BuildGen, CollectKeysBase, EndFrame, KeyCacheTarget,
    MatchFlow, MatchKeyProbe, NO_STOP_REGION, RootNode, SiblingIndexTag, SlotSelect,
};
use super::super::types::{
    AxisEval, CachedDirectItem, Cand, CandFound, DirectItemsSlot, IndexBuildTarget, KeyedPlan,
    KeyedProbeState, PlanInit, RebuiltSiblingSlot, SiblingBuildBegin,
};
use super::{MatcherSessionService, cache, keyed_extract, local};
use crate::direct_match::concepts::program_ir::schema::DirectBoundNode;
use crate::direct_match::concepts::vm_ir::schema::{AncScope, AxisExec, KeyOrderGuard, SibKeyMode};
use crate::direct_match::concepts::vm_ops::schema::SibAxisData;
use crate::direct_walk::schema::AncestorFrame;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_tree::interface::SyntaxTreeServicePort;
use ryo_language::{Count, Flag};
use ryo_plan::pattern_plan::types::{MatchProperty, Navigation};

/// Prove whether `plan.owner_bound` is strictly the root sibling item at `plan.opos` that is
/// guaranteed to be a member of the cached sibling index for `(parent, spec.edge_id, saved_mode)`.
fn prove_owner_is_indexed_self<Node>(
    dir_slot: &DirectItemsSlot<Node>,
    owner_slot: Count,
    spec: &SibAxisData,
    plan: &KeyedPlan<Node>,
) -> Flag
where
    Node: Copy + PartialEq,
{
    if plan.is_child_nav == Flag::Raised
        || plan.key_is_root == Flag::Lowered
        || plan.cacheable == Flag::Lowered
        || spec.src != 0
        || owner_slot != Count(0)
    {
        return Flag::Lowered;
    }
    let Some(&item) = dir_slot.active.items.get(plan.opos.0) else {
        return Flag::Lowered;
    };
    let CandFound::Found(cand) = item.into_cand(plan.parent, spec.element) else {
        return Flag::Lowered;
    };
    if local::cand_matches_kind(cand, &spec.kinds) == Flag::Lowered {
        return Flag::Lowered;
    }
    let self_bound = local::make_bound_slot(owner_slot, cand);
    let nodes_same = match (self_bound.node, plan.owner_bound.node) {
        (DirectBoundNode::Node(left), DirectBoundNode::Node(right)) => left == right,
        (
            DirectBoundNode::Token {
                owner: left_owner,
                token: left_tok,
            },
            DirectBoundNode::Token {
                owner: right_owner,
                token: right_tok,
            },
        ) => {
            left_owner == right_owner
                && left_tok.span == right_tok.span
                && left_tok.kind == right_tok.kind
        }
        (DirectBoundNode::Leaf, DirectBoundNode::Leaf) => true,
        (
            DirectBoundNode::Node(_) | DirectBoundNode::Token { .. } | DirectBoundNode::Leaf,
            DirectBoundNode::Node(_) | DirectBoundNode::Token { .. } | DirectBoundNode::Leaf,
        ) => false,
    };
    let exact_same = self_bound.start == plan.owner_bound.start
        && self_bound.end == plan.owner_bound.end
        && self_bound.id == plan.owner_bound.id
        && nodes_same
        && (plan.property != MatchProperty::FieldIndex
            || self_bound.field_index == plan.owner_bound.field_index);
    if exact_same {
        Flag::Raised
    } else {
        Flag::Lowered
    }
}

impl<Owner, T> MatcherSessionService<'_, Owner, T>
where
    Owner: MatcherServicePort,
    T: SyntaxTreeServicePort,
{
    /// Decode `spec.key_mode`, locate the owner bound slot, and check trivial empty cases.
    fn decode_keyed_plan(
        &self,
        parent: AncestorFrame<T::Node>,
        sidx: Count,
        opos: Count,
        spec: &SibAxisData,
        exec: AxisExec,
    ) -> Result<PlanInit<T::Node>, WalkError> {
        let (sibling, owner_slot, property, key_is_root, cacheable) = match spec.key_mode {
            SibKeyMode::KeyedRoot {
                sibling,
                owner,
                property,
                cacheable,
            } => (
                sibling,
                owner,
                property,
                Flag::Raised,
                if cacheable == AncScope::Track {
                    Flag::Raised
                } else {
                    Flag::Lowered
                },
            ),
            SibKeyMode::KeyedNested {
                sibling,
                owner,
                property,
                cacheable,
            } => (
                sibling,
                owner,
                property,
                Flag::Lowered,
                if cacheable == AncScope::Track {
                    Flag::Raised
                } else {
                    Flag::Lowered
                },
            ),
            SibKeyMode::Unkeyed => return Ok(PlanInit::Empty),
        };
        let BoundSlotLookup::Found(owner_bound) = self.state.find_slot(owner_slot) else {
            return Err(WalkError::Library);
        };
        let is_child_nav = if matches!(spec.nav, Navigation::Field(_) | Navigation::Child) {
            Flag::Raised
        } else {
            Flag::Lowered
        };
        let reverse_last = if exec == AxisExec::CollectLast {
            Flag::Raised
        } else {
            Flag::Lowered
        };
        let Some(dir_slot) = self.state.direct_items.slots.get(sidx.0) else {
            return Ok(PlanInit::Empty);
        };
        let n_items = dir_slot.active.items.len();
        if n_items == 0
            || (is_child_nav == Flag::Raised
                && key_is_root == Flag::Raised
                && spec.order_guard == KeyOrderGuard::AfterOwnerStart
                && n_items <= 1)
            || (is_child_nav == Flag::Lowered
                && ((spec.nav == Navigation::After && opos.0 == 0)
                    || (spec.nav == Navigation::Before && opos.0 + 1 >= n_items)))
        {
            return Ok(PlanInit::Empty);
        }
        let mut plan = KeyedPlan {
            parent,
            sidx,
            opos,
            width: Count(n_items),
            saved_granularity: dir_slot.active.granularity,
            saved_sorted: dir_slot.active.sorted_by_start,
            sibling,
            owner_bound,
            property,
            key_is_root,
            cacheable,
            is_child_nav,
            reverse_last,
            owner_is_indexed_self: Flag::Lowered,
        };
        plan.owner_is_indexed_self = prove_owner_is_indexed_self(dir_slot, owner_slot, spec, &plan);
        Ok(PlanInit::Ready(plan))
    }

    /// Return `Flag::Raised` when a cached sibling index proves no duplicate keys exist
    /// AND `plan.owner_is_indexed_self` proves the owner itself is a member of that index.
    fn try_fast_dup_skip(
        &mut self,
        tag: &SiblingIndexTag<T::Node>,
        plan: &KeyedPlan<T::Node>,
    ) -> Flag {
        let index = &mut self.state.sibling_index;
        if plan.owner_is_indexed_self == Flag::Raised
            && let Some((idx, slot)) = index
                .slots
                .iter_mut()
                .enumerate()
                .find(|(_, slot)| slot.build_depth == BuildDepth(0) && &slot.tag == tag)
            && slot.has_any_duplicate == Flag::Lowered
        {
            slot.credit = index.order.touch(Count(idx), plan.width);
            return Flag::Raised;
        }
        Flag::Lowered
    }

    /// Ephemeral projections occupy a slot only while building or probing.
    fn select_ephemeral_sibling_slot(&mut self, width: Count) -> Result<SlotSelect, WalkError> {
        Ok(SlotSelect {
            idx: self.state.sibling_index.evict(width)?,
            hit: Flag::Lowered,
        })
    }

    /// Initialize `sibling_index.slots[target.kslot]` and detach direct items while preserving every view.
    fn begin_sibling_index_build(
        &mut self,
        target: IndexBuildTarget<T::Node>,
        plan: &KeyedPlan<T::Node>,
    ) -> SiblingBuildBegin<T::Node> {
        let group = self.state.direct_items.detach(target.sidx);
        self.state.sibling_index.next_gen =
            BuildGen(self.state.sibling_index.next_gen.0.wrapping_add(1));
        let build_gen = self.state.sibling_index.next_gen;
        if let Some(idx_slot) = self.state.sibling_index.slots.get_mut(target.kslot.0) {
            idx_slot.tag = if plan.cacheable == Flag::Raised {
                target.tag
            } else {
                cache::empty_sibling_tag()
            };
            idx_slot.buckets.clear();
            if idx_slot.buckets.capacity() > SIBLING_BUCKETS_RETAIN_CAP {
                idx_slot.buckets.shrink_to(SIBLING_BUCKETS_RETAIN_CAP);
            }
            idx_slot.bucket_entries.clear();
            if idx_slot.bucket_entries.capacity() > SCRATCH_RETAIN_CAP {
                idx_slot.bucket_entries.shrink_to(SCRATCH_RETAIN_CAP);
            }
            idx_slot.has_any_duplicate = if plan.is_child_nav == Flag::Lowered
                && plan.key_is_root == Flag::Raised
                && plan.cacheable == Flag::Raised
            {
                Flag::Lowered
            } else {
                Flag::Raised
            };
            idx_slot.build_gen = build_gen;
            idx_slot.build_depth = BuildDepth(idx_slot.build_depth.0.saturating_add(1));
        }
        SiblingBuildBegin { group, build_gen }
    }

    /// Run one nested `CollectKeys` sub-block for sibling candidate `cand` at index `idx`.
    fn collect_nested_sibling_key(
        &mut self,
        axis: &mut AxisEval<'_, '_, '_, T::Node>,
        kslot: Count,
        build_gen: BuildGen,
        plan: &KeyedPlan<T::Node>,
        cand: Cand<T::Node>,
        idx: Count,
    ) -> Result<(), WalkError> {
        let saved = self.state.slots.len();
        let saved_anc_pool = Count(self.state.anc_pool.len());
        let depth = self.state.cont_depth;
        self.state.set_reg(axis.sess.dst, cand);
        let Some(frame_slot) = self.state.conts.get_mut(depth.0) else {
            return Err(WalkError::Library);
        };
        *frame_slot = EndFrame::CollectKeys {
            target: KeyCacheTarget::Sibling,
            base_slot_len: saved,
            sibling: plan.sibling,
            property: plan.property,
            idx,
            kslot,
            stop_region: NO_STOP_REGION,
            build_gen,
        };
        let Some(end_slot) = self.state.cont_end_pc.get_mut(depth.0) else {
            return Err(WalkError::Library);
        };
        *end_slot = axis.sess.end_pc;
        self.state.cont_depth = Count(depth.0 + 1);
        let prev_ckb = self.state.collect_keys_base;
        if plan.cacheable == Flag::Raised {
            self.state.collect_keys_base = CollectKeysBase::Active(saved);
        }
        let exec_res = self.exec_ops(axis.run, axis.sess.sub_pc);
        self.state.collect_keys_base = prev_ckb;
        self.state.cont_depth = depth;
        self.state.truncate_slots(saved);
        self.state.unwind_anc_pool(saved_anc_pool);
        match exec_res {
            Ok(MatchFlow::Continue | MatchFlow::Stop) => Ok(()),
            Err(err) => Err(err),
        }
    }

    /// Populate `sibling_index.slots[target.kslot]` from the direct items of `plan.parent`,
    /// returning the new monotonic `build_gen` and restoring direct items before returning.
    fn build_sibling_index(
        &mut self,
        axis: &mut AxisEval<'_, '_, '_, T::Node>,
        target: IndexBuildTarget<T::Node>,
        spec: &SibAxisData,
        plan: &KeyedPlan<T::Node>,
    ) -> Result<BuildGen, WalkError> {
        let SiblingBuildBegin { group, build_gen } = self.begin_sibling_index_build(target, plan);
        let items = &group.active.items;
        let base_heads = Count(self.state.sibling_index.build_heads.len());
        let base_links = Count(self.state.sibling_index.build_links.len());
        let full_cache = plan.is_child_nav == Flag::Lowered
            && plan.key_is_root == Flag::Raised
            && plan.cacheable == Flag::Raised;
        let skip_first = !full_cache && spec.nav == Navigation::Before;
        let skip_last = !full_cache && spec.nav == Navigation::After;
        let last_idx = items.len().saturating_sub(1);
        let mut build_res: Result<(), WalkError> = Ok(());
        for (idx, &item) in items.iter().enumerate() {
            if (skip_first && idx == 0) || (skip_last && idx == last_idx) {
                continue;
            }
            if let Navigation::Field(req_field) = spec.nav
                && !matches!(item, CachedDirectItem::Node { facts, .. } if facts.field == req_field)
            {
                continue;
            }
            let CandFound::Found(cand) = item.into_cand(plan.parent, spec.element) else {
                continue;
            };
            if local::cand_matches_kind(cand, &spec.kinds) == Flag::Lowered {
                continue;
            }
            if plan.key_is_root == Flag::Raised {
                let bound = local::make_bound_slot(plan.sibling, cand);
                match self.eval_key_hash(axis.run.step.source, bound, plan.property) {
                    Ok(MatchKeyProbe::Present(key_hash)) => {
                        if let Err(err) = keyed_extract::record_key_hash(
                            &mut self.state.sibling_index,
                            target.kslot,
                            key_hash,
                            Count(idx),
                        ) {
                            build_res = Err(err);
                            break;
                        }
                    }
                    Ok(MatchKeyProbe::Absent) => {}
                    Err(err) => {
                        build_res = Err(err);
                        break;
                    }
                }
            } else {
                match self.collect_nested_sibling_key(
                    axis,
                    target.kslot,
                    build_gen,
                    plan,
                    cand,
                    Count(idx),
                ) {
                    Ok(()) => {}
                    Err(err) => {
                        build_res = Err(err);
                        break;
                    }
                }
            }
        }
        let seal_res = if self.state.sibling_index.build_heads.len() > base_heads.0 {
            if build_res.is_ok() {
                self.state
                    .sibling_index
                    .seal_buckets(target.kslot, base_heads, base_links)
            } else {
                self.state
                    .sibling_index
                    .rewind_build_scratch(base_heads, base_links);
                Ok(())
            }
        } else {
            Ok(())
        };
        if let Some(idx_slot) = self.state.sibling_index.slots.get_mut(target.kslot.0) {
            idx_slot.build_depth = BuildDepth(idx_slot.build_depth.0.saturating_sub(1));
        }
        self.state.direct_items.restore(target.sidx, group);
        build_res?;
        seal_res?;
        Ok(build_gen)
    }

    /// Rebuild an evicted sibling key slot during lazy bucket iteration without disturbing `key_stack`.
    pub(super) fn rebuild_evicted_index(
        &mut self,
        axis: &mut AxisEval<'_, '_, '_, T::Node>,
        tag: SiblingIndexTag<T::Node>,
        spec: &SibAxisData,
        plan: &KeyedPlan<T::Node>,
    ) -> Result<RebuiltSiblingSlot, WalkError> {
        let saved_filter = if axis.sess.key_pushed == Flag::Raised {
            self.state.key_stack.pop()
        } else {
            None
        };
        let next_sidx =
            self.ensure_direct_items_exact(axis.run.step, plan.parent.node, plan.saved_granularity);
        let sel_res = if plan.cacheable == Flag::Raised {
            self.state.sibling_index.select(&tag, plan.width)
        } else {
            self.select_ephemeral_sibling_slot(plan.width)
        };
        let sel = match sel_res {
            Ok(selected) => selected,
            Err(err) => {
                if let Some(filter) = saved_filter {
                    self.state.key_stack.push(filter);
                }
                return Err(err);
            }
        };
        let build_res = if plan.cacheable == Flag::Raised && sel.hit == Flag::Raised {
            self.state
                .sibling_index
                .slots
                .get(sel.idx.0)
                .map(|slot| slot.build_gen)
                .ok_or(WalkError::Library)
        } else {
            self.build_sibling_index(
                axis,
                IndexBuildTarget {
                    sidx: next_sidx,
                    kslot: sel.idx,
                    tag,
                },
                spec,
                plan,
            )
        };
        if let Some(filter) = saved_filter {
            self.state.key_stack.push(filter);
        }
        let build_gen = build_res?;
        Ok(RebuiltSiblingSlot {
            kslot: sel.idx,
            build_gen,
            sidx: next_sidx,
        })
    }

    /// Evaluate a keyed sibling or child axis through the single canonical O(1) hash index.
    pub(super) fn eval_keyed(
        &mut self,
        axis: &mut AxisEval<'_, '_, '_, T::Node>,
        parent: AncestorFrame<T::Node>,
        sidx: Count,
        opos: Count,
        spec: &SibAxisData,
    ) -> Result<MatchFlow, WalkError> {
        let PlanInit::Ready(plan) =
            self.decode_keyed_plan(parent, sidx, opos, spec, axis.sess.exec())?
        else {
            return self.finish_axis(axis, AxisStep::More);
        };
        let tag = SiblingIndexTag {
            owner: RootNode::Bound(plan.parent.node),
            edge: spec.edge_id,
            granularity: plan.saved_granularity,
        };
        if self.try_fast_dup_skip(&tag, &plan) == Flag::Raised {
            return self.finish_axis(axis, AxisStep::More);
        }
        let MatchKeyProbe::Present(wanted_hash) =
            self.eval_key_hash(axis.run.step.source, plan.owner_bound, plan.property)?
        else {
            return self.finish_axis(axis, AxisStep::More);
        };
        let sel = if plan.cacheable == Flag::Raised {
            self.state.sibling_index.select(&tag, plan.width)?
        } else {
            self.select_ephemeral_sibling_slot(plan.width)?
        };
        let expected_gen = if plan.cacheable == Flag::Lowered || sel.hit == Flag::Lowered {
            self.build_sibling_index(
                axis,
                IndexBuildTarget {
                    sidx: plan.sidx,
                    kslot: sel.idx,
                    tag,
                },
                spec,
                &plan,
            )?
        } else {
            self.state
                .sibling_index
                .slots
                .get(sel.idx.0)
                .ok_or(WalkError::Library)?
                .build_gen
        };
        let probe_state = KeyedProbeState {
            kslot: sel.idx,
            expected_gen,
            wanted_hash,
        };
        if plan.reverse_last == Flag::Raised {
            self.eval_keyed_lazy_rev(axis, probe_state, tag, spec, &plan)
        } else {
            self.eval_keyed_lazy_fwd(axis, probe_state, tag, spec, &plan)
        }
    }
}
