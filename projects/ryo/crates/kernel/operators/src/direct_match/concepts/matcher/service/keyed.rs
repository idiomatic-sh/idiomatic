//! Canonical O(1) hash-indexed keyed sibling executor (`eval_keyed`).

use super::super::interface::MatcherServicePort;
use super::super::types::{
    AxisSession, AxisStep, CachedDirectItem, CandFound, CollectKeysBase, DirectItemsGranularity,
    DirectItemsSlot, EndFrame, HashedKey, KeyCacheTarget, MatchFlow, MatchKeyProbe, RootNode,
    SiblingIndexTag, SlotLookup, SlotSelect, VmRun,
};
use super::{MatcherSessionService, cache, dispatch, keyed_extract, local, session, sibling};
use crate::direct_match::concepts::vm_ir::ops::SibAxisData;
use crate::direct_match::concepts::vm_ir::schema::{AncScope, AxisExec, KeyOrderGuard, SibKeyMode};
use crate::direct_match::schema::BoundSlot;
use crate::direct_match::schema::internal::DirectBoundNode;
use crate::direct_walk::schema::AncestorFrame;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_tree::interface::SyntaxTreeServicePort;
use ryo_language::{Count, Flag};
use ryo_plan::pattern_plan::types::{MatchProperty, Navigation};
use std::mem;

mod probe;

/// Decoded keyed-sibling parameters unpacked from `SibKeyMode` and owner context.
struct KeyedPlan<Node> {
    /// Parent AST node frame owning the direct-items list.
    parent: AncestorFrame<Node>,
    /// Slot index in `DirectItemsCache`.
    sidx: Count,
    /// Owner position in the parent direct-items list.
    opos: Count,
    /// Saved direct-items granularity for restoration after indexing.
    saved_granularity: DirectItemsGranularity,
    /// Saved direct-items sortedness flag for restoration after indexing.
    saved_sorted: Flag,
    /// Sibling capture slot ordinal supplying the build-side key.
    sibling: Count,
    /// Bound owner slot supplying the probe-side key.
    owner_bound: BoundSlot<Node>,
    /// Property hashed for the sibling key join.
    property: MatchProperty,
    /// Raised when the key comes from the root sibling candidate itself.
    key_is_root: Flag,
    /// Raised when the hash index may be cached across siblings.
    cacheable: Flag,
    /// Raised for keyed child/field navigation.
    is_child_nav: Flag,
    /// Raised for reverse-order `CollectLast` scanning.
    reverse_last: Flag,
    /// Raised ONLY when `owner_bound` is proven to be the exact root sibling item indexed at `opos`.
    owner_is_indexed_self: Flag,
}

/// Active hash-index probe metadata bundled to keep helper signatures compact.
#[derive(Clone, Copy)]
struct KeyedProbeState {
    /// Selected slot index in `SiblingKeyCache`.
    kslot: usize,
    /// Expected monotonic build generation of `SiblingKeyCache::slots[kslot]`.
    expected_gen: u64,
    /// Probe-side hashed key computed from the owner slot.
    wanted_hash: HashedKey,
}

/// Outcome of decoding `SibKeyMode` and validating basic non-emptiness bounds.
enum PlanInit<Node> {
    /// No candidates can possibly match; finish the axis immediately.
    Empty,
    /// Valid keyed-sibling execution plan.
    Ready(KeyedPlan<Node>),
}

/// Test structural equality between two `DirectBoundNode` handles.
#[inline]
fn bound_nodes_equal<Node>(lhs: DirectBoundNode<Node>, rhs: DirectBoundNode<Node>) -> Flag
where
    Node: PartialEq,
{
    let same = match (lhs, rhs) {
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
    if same { Flag::Raised } else { Flag::Lowered }
}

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
    let Some(&item) = dir_slot.items.get(plan.opos.0) else {
        return Flag::Lowered;
    };
    let CandFound::Found(cand) = item.into_cand(plan.parent, spec.element) else {
        return Flag::Lowered;
    };
    if local::cand_matches_kind(cand, &spec.kinds) == Flag::Lowered {
        return Flag::Lowered;
    }
    let self_bound = local::make_bound_slot(owner_slot, cand);
    let exact_same = self_bound.start == plan.owner_bound.start
        && self_bound.end == plan.owner_bound.end
        && self_bound.id == plan.owner_bound.id
        && bound_nodes_equal(self_bound.node, plan.owner_bound.node) == Flag::Raised
        && (plan.property != MatchProperty::FieldIndex
            || self_bound.field_index == plan.owner_bound.field_index);
    if exact_same {
        Flag::Raised
    } else {
        Flag::Lowered
    }
}

/// Decode `spec.key_mode`, locate the owner bound slot, and check trivial empty cases.
fn decode_keyed_plan<Owner, T>(
    session_svc: &MatcherSessionService<'_, Owner, T>,
    parent: AncestorFrame<T::Node>,
    sidx: Count,
    opos: Count,
    spec: &SibAxisData,
    exec: AxisExec,
) -> Result<PlanInit<T::Node>, WalkError>
where
    Owner: MatcherServicePort,
    T: SyntaxTreeServicePort,
{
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
    let SlotLookup::Found(owner_bound) = session_svc.state.find_slot(owner_slot) else {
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
    let Some(dir_slot) = session_svc.state.direct_items.slots.get(sidx.0) else {
        return Ok(PlanInit::Empty);
    };
    let n_items = dir_slot.items.len();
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
        saved_granularity: dir_slot.granularity,
        saved_sorted: dir_slot.sorted_by_start,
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
fn try_fast_dup_skip<Owner, T>(
    session_svc: &mut MatcherSessionService<'_, Owner, T>,
    tag: &SiblingIndexTag<T::Node>,
    plan: &KeyedPlan<T::Node>,
) -> Flag
where
    Owner: MatcherServicePort,
    T: SyntaxTreeServicePort,
{
    if plan.owner_is_indexed_self == Flag::Raised
        && let Some(hit_idx) = session_svc
            .state
            .sibling_index
            .slots
            .iter()
            .position(|slot| slot.build_depth == 0 && &slot.tag == tag)
        && session_svc
            .state
            .sibling_index
            .slots
            .get(hit_idx)
            .is_some_and(|slot| slot.has_any_duplicate == Flag::Lowered)
    {
        session_svc.state.sibling_index.lru_tick =
            session_svc.state.sibling_index.lru_tick.wrapping_add(1);
        let tick = session_svc.state.sibling_index.lru_tick;
        if let Some(slot) = session_svc.state.sibling_index.slots.get_mut(hit_idx) {
            slot.last_used = tick;
        }
        return Flag::Raised;
    }
    Flag::Lowered
}

/// Restore temporarily taken direct items back into `DirectItemsCache::slots[sidx]`.
fn restore_direct_items<Owner, T>(
    session_svc: &mut MatcherSessionService<'_, Owner, T>,
    sidx: Count,
    items: Vec<CachedDirectItem<T::Node>>,
    plan: &KeyedPlan<T::Node>,
) where
    Owner: MatcherServicePort,
    T: SyntaxTreeServicePort,
{
    if let Some(slot) = session_svc.state.direct_items.slots.get_mut(sidx.0) {
        slot.owner = RootNode::Bound(plan.parent.node);
        slot.granularity = plan.saved_granularity;
        slot.sorted_by_start = plan.saved_sorted;
        slot.items = items;
    }
}

/// Target cache slots and tag for `build_sibling_index`.
#[derive(Clone, Copy)]
struct IndexBuildTarget<Node> {
    /// Direct-items cache slot supplying parent child items.
    sidx: Count,
    /// Destination slot index in `SiblingKeyCache`.
    kslot: usize,
    /// Cache identity tag written when the index is cacheable.
    tag: SiblingIndexTag<Node>,
}

/// Reset and pin `sibling_index.slots[target.kslot]` for a new index build, returning its `build_gen`.
fn init_sibling_index_slot<Owner, T>(
    session_svc: &mut MatcherSessionService<'_, Owner, T>,
    target: IndexBuildTarget<T::Node>,
    plan: &KeyedPlan<T::Node>,
) -> u64
where
    Owner: MatcherServicePort,
    T: SyntaxTreeServicePort,
{
    session_svc.state.sibling_index.next_gen =
        session_svc.state.sibling_index.next_gen.wrapping_add(1);
    let build_gen = session_svc.state.sibling_index.next_gen;
    if let Some(idx_slot) = session_svc.state.sibling_index.slots.get_mut(target.kslot) {
        idx_slot.tag = if plan.cacheable == Flag::Raised {
            target.tag
        } else {
            cache::empty_sibling_tag()
        };
        idx_slot.buckets.clear();
        idx_slot.has_any_duplicate = if plan.is_child_nav == Flag::Lowered
            && plan.key_is_root == Flag::Raised
            && plan.cacheable == Flag::Raised
        {
            Flag::Lowered
        } else {
            Flag::Raised
        };
        idx_slot.build_gen = build_gen;
        idx_slot.build_depth = idx_slot.build_depth.saturating_add(1);
    }
    build_gen
}

/// Populate `sibling_index.slots[target.kslot]` from the direct items of `plan.parent`,
/// returning the new monotonic `build_gen` and restoring direct items before returning.
fn build_sibling_index<Owner, T>(
    session_svc: &mut MatcherSessionService<'_, Owner, T>,
    run: &mut VmRun<'_, '_, T::Node>,
    target: IndexBuildTarget<T::Node>,
    spec: &SibAxisData,
    plan: &KeyedPlan<T::Node>,
    sess: &AxisSession,
) -> Result<u64, WalkError>
where
    Owner: MatcherServicePort,
    T: SyntaxTreeServicePort,
{
    let items = match session_svc.state.direct_items.slots.get_mut(target.sidx.0) {
        Some(slot) => {
            slot.owner = RootNode::Unset;
            mem::take(&mut slot.items)
        }
        None => Vec::new(),
    };
    let build_gen = init_sibling_index_slot(session_svc, target, plan);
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
            match keyed_extract::eval_key_hash(session_svc, run.step.source, bound, plan.property) {
                Ok(MatchKeyProbe::Present(key_hash)) => {
                    if let Some(idx_slot) =
                        session_svc.state.sibling_index.slots.get_mut(target.kslot)
                    {
                        keyed_extract::record_key_hash(idx_slot, key_hash, Count(idx));
                    }
                }
                Ok(MatchKeyProbe::Absent) => {}
                Err(err) => {
                    build_res = Err(err);
                    break;
                }
            }
        } else {
            let saved = session_svc.state.slots.len();
            let saved_anc_pool = session_svc.state.anc_pool.len();
            let depth = session_svc.state.cont_depth.0;
            session_svc.state.set_reg(sess.dst, cand);
            let Some(frame_slot) = session_svc.state.conts.get_mut(depth) else {
                build_res = Err(WalkError::Library);
                break;
            };
            *frame_slot = EndFrame::CollectKeys {
                target: KeyCacheTarget::Sibling,
                base_slot_len: Count(saved),
                sibling: plan.sibling,
                property: plan.property,
                idx: Count(idx),
                kslot: Count(target.kslot),
                build_gen,
            };
            let Some(end_slot) = session_svc.state.cont_end_pc.get_mut(depth) else {
                build_res = Err(WalkError::Library);
                break;
            };
            *end_slot = sess.end_pc;
            session_svc.state.cont_depth = Count(depth + 1);
            let prev_ckb = session_svc.state.collect_keys_base;
            if plan.cacheable == Flag::Raised {
                session_svc.state.collect_keys_base = CollectKeysBase::Active(Count(saved));
            }
            let exec_res = dispatch::exec_ops(session_svc, run, sess.sub_pc);
            session_svc.state.collect_keys_base = prev_ckb;
            session_svc.state.cont_depth = Count(depth);
            session_svc.state.slots.truncate(saved);
            session_svc.state.anc_pool.truncate(saved_anc_pool);
            match exec_res {
                Ok(MatchFlow::Continue | MatchFlow::Stop) => {}
                Err(err) => {
                    build_res = Err(err);
                    break;
                }
            }
        }
    }
    if let Some(idx_slot) = session_svc.state.sibling_index.slots.get_mut(target.kslot) {
        idx_slot.build_depth = idx_slot.build_depth.saturating_sub(1);
    }
    restore_direct_items(session_svc, target.sidx, items, plan);
    build_res?;
    Ok(build_gen)
}

/// Select an unpinned LRU slot in `SiblingKeyCache` for a cacheable sibling index.
fn select_cached_sibling_slot<Owner, T>(
    session_svc: &mut MatcherSessionService<'_, Owner, T>,
    tag: &SiblingIndexTag<T::Node>,
) -> Result<SlotSelect, WalkError>
where
    Owner: MatcherServicePort,
    T: SyntaxTreeServicePort,
{
    session_svc.state.sibling_index.select(tag)
}

/// Select an unpinned LRU slot in `SiblingKeyCache` for an uncached ephemeral sibling index.
fn select_ephemeral_sibling_slot<Owner, T>(
    session_svc: &mut MatcherSessionService<'_, Owner, T>,
) -> Result<SlotSelect, WalkError>
where
    Owner: MatcherServicePort,
    T: SyntaxTreeServicePort,
{
    session_svc.state.sibling_index.lru_tick =
        session_svc.state.sibling_index.lru_tick.wrapping_add(1);
    let tick = session_svc.state.sibling_index.lru_tick;
    let idx = session_svc.state.sibling_index.lru_slot()?;
    if let Some(slot) = session_svc.state.sibling_index.slots.get_mut(idx.0) {
        slot.last_used = tick;
    }
    Ok(SlotSelect {
        idx,
        hit: Flag::Lowered,
    })
}

/// Rebuild an evicted sibling key slot during lazy bucket iteration without disturbing `key_stack`.
fn rebuild_evicted_index<Owner, T>(
    session_svc: &mut MatcherSessionService<'_, Owner, T>,
    run: &mut VmRun<'_, '_, T::Node>,
    cur_sidx: &mut Count,
    tag: SiblingIndexTag<T::Node>,
    spec: &SibAxisData,
    plan: &KeyedPlan<T::Node>,
    sess: &AxisSession,
) -> Result<(usize, u64), WalkError>
where
    Owner: MatcherServicePort,
    T: SyntaxTreeServicePort,
{
    let saved_filter = if sess.key_pushed == Flag::Raised {
        session_svc.state.key_stack.pop()
    } else {
        None
    };
    *cur_sidx = sibling::ensure_direct_items_exact(
        session_svc,
        run.step,
        plan.parent.node,
        plan.saved_granularity,
    );
    let sel_res = if plan.cacheable == Flag::Raised {
        select_cached_sibling_slot(session_svc, &tag)
    } else {
        select_ephemeral_sibling_slot(session_svc)
    };
    let sel = match sel_res {
        Ok(selected) => selected,
        Err(err) => {
            if let Some(filter) = saved_filter {
                session_svc.state.key_stack.push(filter);
            }
            return Err(err);
        }
    };
    let build_res = if plan.cacheable == Flag::Raised && sel.hit == Flag::Raised {
        Ok(session_svc
            .state
            .sibling_index
            .slots
            .get(sel.idx.0)
            .map_or(0, |slot| slot.build_gen))
    } else {
        build_sibling_index(
            session_svc,
            run,
            IndexBuildTarget {
                sidx: *cur_sidx,
                kslot: sel.idx.0,
                tag,
            },
            spec,
            plan,
            sess,
        )
    };
    if let Some(filter) = saved_filter {
        session_svc.state.key_stack.push(filter);
    }
    let rebuilt_gen = build_res?;
    Ok((sel.idx.0, rebuilt_gen))
}

/// Evaluate a keyed sibling or child axis through the single canonical O(1) hash index.
pub(super) fn eval_keyed<Owner, T>(
    session_svc: &mut MatcherSessionService<'_, Owner, T>,
    run: &mut VmRun<'_, '_, T::Node>,
    parent: AncestorFrame<T::Node>,
    sidx: Count,
    opos: Count,
    spec: &SibAxisData,
    sess: AxisSession,
) -> Result<MatchFlow, WalkError>
where
    Owner: MatcherServicePort,
    T: SyntaxTreeServicePort,
{
    let PlanInit::Ready(plan) =
        decode_keyed_plan(session_svc, parent, sidx, opos, spec, sess.exec())?
    else {
        return session::finish_axis(session_svc, run, &sess, AxisStep::More);
    };
    let tag = SiblingIndexTag {
        owner: RootNode::Bound(plan.parent.node),
        edge: spec.edge_id,
        granularity: plan.saved_granularity,
    };
    if try_fast_dup_skip(session_svc, &tag, &plan) == Flag::Raised {
        return session::finish_axis(session_svc, run, &sess, AxisStep::More);
    }
    let MatchKeyProbe::Present(wanted_hash) = keyed_extract::eval_key_hash(
        session_svc,
        run.step.source,
        plan.owner_bound,
        plan.property,
    )?
    else {
        return session::finish_axis(session_svc, run, &sess, AxisStep::More);
    };
    let sel = if plan.cacheable == Flag::Raised {
        select_cached_sibling_slot(session_svc, &tag)?
    } else {
        select_ephemeral_sibling_slot(session_svc)?
    };
    let expected_gen = if plan.cacheable == Flag::Lowered || sel.hit == Flag::Lowered {
        build_sibling_index(
            session_svc,
            run,
            IndexBuildTarget {
                sidx: plan.sidx,
                kslot: sel.idx.0,
                tag,
            },
            spec,
            &plan,
            &sess,
        )?
    } else {
        session_svc
            .state
            .sibling_index
            .slots
            .get(sel.idx.0)
            .map_or(0, |slot| slot.build_gen)
    };
    let probe_state = KeyedProbeState {
        kslot: sel.idx.0,
        expected_gen,
        wanted_hash,
    };
    probe::eval_keyed_lazy(session_svc, run, probe_state, tag, spec, &plan, sess)
}
