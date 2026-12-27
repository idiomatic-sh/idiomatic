//! Canonical O(1) hash-indexed keyed descendant (`contains`) executor backed by `DescKeyCache`.

use super::super::constants::UNRESOLVED_FI;
use super::super::interface::MatcherServicePort;
use super::super::types::{
    AxisSession, AxisStep, CachedDescNode, Cand, DescIndexTag, DescKeyIndex, DescWorkItem,
    EndFrame, HashedKey, KeyCacheTarget, MatchFlow, MatchKeyProbe, RootNode, SlotLookup,
    SlotSelect, VmRun,
};
use super::{MatcherSessionService, cache, descendant, dispatch, keyed_extract, local, session};
use crate::direct_match::concepts::vm_ir::ops::DescAxisData;
use crate::direct_match::concepts::vm_ir::schema::{AncScope, AxisExec, SibKeyMode};
use crate::direct_match::schema::BoundSlot;
use crate::direct_walk::schema::AncestorFrame;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_tree::interface::SyntaxTreeServicePort;
use ryo_language::walk::concepts::syntax_tree::schema::NodeFacts;
use ryo_language::{Count, Flag};
use ryo_plan::pattern_plan::types::MatchProperty;

mod probe;

/// Entrypoint owner node and resolved byte-offset bounds for `exec_desc_keyed`.
#[derive(Clone, Copy)]
pub(super) struct DescKeyedEntry<Node> {
    /// Subtree root AST node owning the descendant index.
    pub(super) owner_node: Node,
    /// Cached facts of `owner_node`.
    pub(super) owner_facts: NodeFacts,
    /// Minimum allowed `span.end` byte offset.
    pub(super) min_end_req: u32,
    /// Maximum allowed `span.start` byte offset.
    pub(super) max_start_allowed: u32,
}

/// Decoded keyed-descendant execution parameters unpacked from `SibKeyMode` and owner context.
pub(super) struct DescKeyedPlan<Node> {
    /// Subtree root AST node owning the descendant index.
    pub(super) owner_node: Node,
    /// Cached facts of `owner_node`.
    pub(super) owner_facts: NodeFacts,
    /// Capture slot ordinal inside the descendant sub-program supplying the build-side key.
    pub(super) sibling: Count,
    /// Bound outer capture slot supplying the probe-side key.
    pub(super) owner_bound: BoundSlot<Node>,
    /// Shared indexed property used for hash bucketing and exact verification.
    pub(super) property: MatchProperty,
    /// Raised for `KeyedRoot`, lowered for `KeyedNested`.
    pub(super) key_is_root: Flag,
    /// Raised when the index is reusable across distinct outer rows for `(owner_node, edge_id)`.
    pub(super) cacheable: Flag,
    /// Raised for reverse-order `CollectLast` bucket iteration.
    pub(super) reverse_last: Flag,
    /// Minimum allowed `span.end` byte offset for probe filtering (and ephemeral build pruning).
    pub(super) min_end_req: u32,
    /// Maximum allowed `span.start` byte offset for probe filtering (and ephemeral build pruning).
    pub(super) max_start_allowed: u32,
}

/// Active descendant hash-index probe metadata bundled for lazy bucket iteration.
#[derive(Clone, Copy)]
pub(super) struct DescProbeState {
    /// Selected slot index in `DescKeyCache`.
    pub(super) dslot: usize,
    /// Expected monotonic build generation of `DescKeyCache::slots[dslot]`.
    pub(super) expected_gen: u64,
    /// Probe-side hashed key computed from the owner slot.
    pub(super) wanted_hash: HashedKey,
}

/// Outcome of decoding `spec.key_mode` for keyed descendant execution.
enum DescPlanInit<Node> {
    /// Axis cannot produce matches; finish immediately.
    Empty,
    /// Decoded keyed descendant execution plan.
    Ready(DescKeyedPlan<Node>),
}

/// Decode `spec.key_mode` and resolve the bound probe-side owner slot.
fn decode_desc_plan<Owner, T>(
    session_svc: &MatcherSessionService<'_, Owner, T>,
    entry: DescKeyedEntry<T::Node>,
    spec: &DescAxisData,
    exec: AxisExec,
) -> Result<DescPlanInit<T::Node>, WalkError>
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
        SibKeyMode::Unkeyed => return Ok(DescPlanInit::Empty),
    };
    let SlotLookup::Found(owner_bound) = session_svc.state.find_slot(owner_slot) else {
        return Err(WalkError::Library);
    };
    if session_svc.tree.is_leaf(entry.owner_node) == Flag::Raised {
        return Ok(DescPlanInit::Empty);
    }
    let reverse_last = if exec == AxisExec::CollectLast {
        Flag::Raised
    } else {
        Flag::Lowered
    };
    Ok(DescPlanInit::Ready(DescKeyedPlan {
        owner_node: entry.owner_node,
        owner_facts: entry.owner_facts,
        sibling,
        owner_bound,
        property,
        key_is_root,
        cacheable,
        reverse_last,
        min_end_req: entry.min_end_req,
        max_start_allowed: entry.max_start_allowed,
    }))
}

/// Reset and pin `desc_index.slots[dslot]` for a new descendant index build, returning its `build_gen`.
fn init_desc_index_slot<Owner, T>(
    session_svc: &mut MatcherSessionService<'_, Owner, T>,
    dslot: usize,
    tag: DescIndexTag<T::Node>,
    plan: &DescKeyedPlan<T::Node>,
) -> u64
where
    Owner: MatcherServicePort,
    T: SyntaxTreeServicePort,
{
    session_svc.state.desc_index.next_gen = session_svc.state.desc_index.next_gen.wrapping_add(1);
    let build_gen = session_svc.state.desc_index.next_gen;
    if let Some(idx_slot) = session_svc.state.desc_index.slots.get_mut(dslot) {
        idx_slot.tag = if plan.cacheable == Flag::Raised {
            tag
        } else {
            cache::empty_desc_tag()
        };
        idx_slot.cands.clear();
        idx_slot.anc_pool.clear();
        idx_slot.buckets.clear();
        idx_slot.build_gen = build_gen;
        idx_slot.build_depth = idx_slot.build_depth.saturating_add(1);
    }
    build_gen
}

/// Append one candidate descendant node (and its relative ancestor slice when `anc == AncScope::Track`)
/// into `idx_slot`, returning its dense candidate index.
fn append_desc_cand<Node>(
    idx_slot: &mut DescKeyIndex<Node>,
    node: Node,
    facts: NodeFacts,
    anc_scope: AncScope,
    rel_ancestors: &[AncestorFrame<Node>],
) -> Result<Count, WalkError>
where
    Node: Copy,
{
    let (anc_start, anc_len) = if anc_scope == AncScope::Track {
        let Ok(start) = u32::try_from(idx_slot.anc_pool.len()) else {
            return Err(WalkError::Library);
        };
        let Ok(len) = u32::try_from(rel_ancestors.len()) else {
            return Err(WalkError::Library);
        };
        idx_slot.anc_pool.extend_from_slice(rel_ancestors);
        (start, len)
    } else {
        (0_u32, 0_u32)
    };
    let cand_idx = Count(idx_slot.cands.len());
    idx_slot.cands.push(CachedDescNode {
        node,
        facts,
        anc_start,
        anc_len,
    });
    Ok(cand_idx)
}

/// Indexing context threaded while populating one `DescKeyIndex` slot.
struct IndexNodeCtx {
    /// Destination slot index in `DescKeyCache`.
    dslot: usize,
    /// Monotonic build generation verifying `dslot` was not overwritten.
    build_gen: u64,
    /// Base length of `run.step.extra_ancestors` before entering `build_desc_index`.
    saved_extra_len: usize,
}

/// Extract key hash(es) for one matching descendant candidate node and record them in `dslot`.
fn index_desc_candidate<Owner, T>(
    session_svc: &mut MatcherSessionService<'_, Owner, T>,
    run: &mut VmRun<'_, '_, T::Node>,
    ctx: &IndexNodeCtx,
    child_entry: (T::Node, NodeFacts),
    spec: &DescAxisData,
    plan: &DescKeyedPlan<T::Node>,
    sess: &AxisSession,
) -> Result<(), WalkError>
where
    Owner: MatcherServicePort,
    T: SyntaxTreeServicePort,
{
    let (child, child_facts) = child_entry;
    let cand = Cand::Node {
        node: child,
        facts: child_facts,
        fi: UNRESOLVED_FI,
    };
    if plan.key_is_root == Flag::Raised {
        let bound = local::make_bound_slot(plan.sibling, cand);
        if let MatchKeyProbe::Present(key_hash) =
            keyed_extract::eval_key_hash(session_svc, run.step.source, bound, plan.property)?
        {
            let rel_anc = run
                .step
                .extra_ancestors
                .get(ctx.saved_extra_len..)
                .ok_or(WalkError::Library)?;
            let idx_slot = session_svc
                .state
                .desc_index
                .slots
                .get_mut(ctx.dslot)
                .ok_or(WalkError::Library)?;
            let cand_idx = append_desc_cand(idx_slot, child, child_facts, spec.anc, rel_anc)?;
            keyed_extract::record_desc_key_hash(idx_slot, key_hash, cand_idx);
        }
        return Ok(());
    }
    let rel_anc = run
        .step
        .extra_ancestors
        .get(ctx.saved_extra_len..)
        .ok_or(WalkError::Library)?;
    let idx_slot = session_svc
        .state
        .desc_index
        .slots
        .get_mut(ctx.dslot)
        .ok_or(WalkError::Library)?;
    let cand_idx = append_desc_cand(idx_slot, child, child_facts, spec.anc, rel_anc)?;
    let saved_slots = session_svc.state.slots.len();
    let depth = session_svc.state.cont_depth.0;
    session_svc.state.set_reg(sess.dst, cand);
    let frame_slot = session_svc
        .state
        .conts
        .get_mut(depth)
        .ok_or(WalkError::Library)?;
    *frame_slot = EndFrame::CollectKeys {
        target: KeyCacheTarget::Descendant,
        base_slot_len: Count(saved_slots),
        sibling: plan.sibling,
        property: plan.property,
        idx: cand_idx,
        kslot: Count(ctx.dslot),
        build_gen: ctx.build_gen,
    };
    let end_slot = session_svc
        .state
        .cont_end_pc
        .get_mut(depth)
        .ok_or(WalkError::Library)?;
    *end_slot = sess.end_pc;
    session_svc.state.cont_depth = Count(depth + 1);
    let exec_res = dispatch::exec_ops(session_svc, run, sess.sub_pc);
    session_svc.state.cont_depth = Count(depth);
    session_svc.state.slots.truncate(saved_slots);
    match exec_res? {
        MatchFlow::Continue | MatchFlow::Stop => Ok(()),
    }
}

/// Populate `desc_index.slots[dslot]` via one iterative preorder DFS over `plan.owner_node`,
/// honoring `stops`, `skip_mask`, `kinds`, and `spec.anc`.
fn build_desc_index<Owner, T>(
    session_svc: &mut MatcherSessionService<'_, Owner, T>,
    run: &mut VmRun<'_, '_, T::Node>,
    dslot: usize,
    tag: DescIndexTag<T::Node>,
    spec: &DescAxisData,
    plan: &DescKeyedPlan<T::Node>,
    sess: &AxisSession,
) -> Result<u64, WalkError>
where
    Owner: MatcherServicePort,
    T: SyntaxTreeServicePort,
{
    let build_gen = init_desc_index_slot(session_svc, dslot, tag, plan);
    let (build_min_end, build_max_start) = if plan.cacheable == Flag::Raised {
        (0_u32, u32::MAX)
    } else {
        (plan.min_end_req, plan.max_start_allowed)
    };
    let saved_extra_len = run.step.extra_ancestors.len();
    let stack_base = session_svc.state.desc_stack.len();
    let track_anc = spec.anc == AncScope::Track;
    if track_anc {
        run.step.extra_ancestors.push(AncestorFrame {
            node: plan.owner_node,
            kind: plan.owner_facts.kind,
        });
    }
    let ctx = IndexNodeCtx {
        dslot,
        build_gen,
        saved_extra_len,
    };
    let build_res = (|| -> Result<(), WalkError> {
        descendant::push_children_reversed(session_svc, plan.owner_node);
        while session_svc.state.desc_stack.len() > stack_base
            && let Some(item) = session_svc.state.desc_stack.pop()
        {
            match item {
                DescWorkItem::Leave => {
                    run.step
                        .extra_ancestors
                        .truncate(run.step.extra_ancestors.len().saturating_sub(1));
                }
                DescWorkItem::Visit(child) => {
                    let child_kind = session_svc.tree.node_kind(child);
                    if descendant::stops_contain(&spec.stops, child_kind) == Flag::Raised {
                        continue;
                    }
                    let child_leaf = session_svc.tree.is_leaf(child);
                    if child_leaf == Flag::Raised || spec.skip_mask[child_kind] == Flag::Raised {
                        if local::kind_filter_matches(&spec.kinds, child_kind) == Flag::Raised {
                            let child_facts = session_svc.tree.node(child);
                            if child_facts.span.end.0 >= build_min_end
                                && child_facts.span.start.0 <= build_max_start
                            {
                                index_desc_candidate(
                                    session_svc,
                                    run,
                                    &ctx,
                                    (child, child_facts),
                                    spec,
                                    plan,
                                    sess,
                                )?;
                            }
                        }
                        continue;
                    }
                    let child_facts = session_svc.tree.node(child);
                    if child_facts.span.end.0 < build_min_end
                        || child_facts.span.start.0 > build_max_start
                    {
                        continue;
                    }
                    if local::kind_filter_matches(&spec.kinds, child_facts.kind) == Flag::Raised {
                        index_desc_candidate(
                            session_svc,
                            run,
                            &ctx,
                            (child, child_facts),
                            spec,
                            plan,
                            sess,
                        )?;
                    }
                    if track_anc {
                        run.step.extra_ancestors.push(AncestorFrame {
                            node: child,
                            kind: child_facts.kind,
                        });
                        session_svc.state.desc_stack.push(DescWorkItem::Leave);
                    }
                    descendant::push_children_reversed(session_svc, child);
                }
            }
        }
        Ok(())
    })();
    run.step.extra_ancestors.truncate(saved_extra_len);
    descendant::release_desc_stack(&mut session_svc.state.desc_stack, stack_base);
    if let Some(idx_slot) = session_svc.state.desc_index.slots.get_mut(dslot) {
        idx_slot.build_depth = idx_slot.build_depth.saturating_sub(1);
    }
    build_res?;
    Ok(build_gen)
}

/// Select an unpinned LRU slot in `DescKeyCache` for an uncached ephemeral descendant index.
fn select_ephemeral_desc_slot<Owner, T>(
    session_svc: &mut MatcherSessionService<'_, Owner, T>,
) -> Result<SlotSelect, WalkError>
where
    Owner: MatcherServicePort,
    T: SyntaxTreeServicePort,
{
    session_svc.state.desc_index.lru_tick = session_svc.state.desc_index.lru_tick.wrapping_add(1);
    let tick = session_svc.state.desc_index.lru_tick;
    let idx = session_svc.state.desc_index.lru_slot()?;
    if let Some(slot) = session_svc.state.desc_index.slots.get_mut(idx.0) {
        slot.last_used = tick;
    }
    Ok(SlotSelect {
        idx,
        hit: Flag::Lowered,
    })
}

/// Rebuild an evicted descendant key slot during lazy bucket iteration without disturbing `key_stack`.
pub(super) fn rebuild_evicted_desc_index<Owner, T>(
    session_svc: &mut MatcherSessionService<'_, Owner, T>,
    run: &mut VmRun<'_, '_, T::Node>,
    tag: DescIndexTag<T::Node>,
    spec: &DescAxisData,
    plan: &DescKeyedPlan<T::Node>,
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
    let sel_res = if plan.cacheable == Flag::Raised {
        session_svc.state.desc_index.select(&tag)
    } else {
        select_ephemeral_desc_slot(session_svc)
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
            .desc_index
            .slots
            .get(sel.idx.0)
            .map_or(0, |slot| slot.build_gen))
    } else {
        build_desc_index(session_svc, run, sel.idx.0, tag, spec, plan, sess)
    };
    if let Some(filter) = saved_filter {
        session_svc.state.key_stack.push(filter);
    }
    let rebuilt_gen = build_res?;
    Ok((sel.idx.0, rebuilt_gen))
}

/// Execute a keyed descendant (`contains`) axis via the canonical O(1) `DescKeyCache`.
pub(super) fn exec_desc_keyed<Owner, T>(
    session_svc: &mut MatcherSessionService<'_, Owner, T>,
    run: &mut VmRun<'_, '_, T::Node>,
    entry: DescKeyedEntry<T::Node>,
    spec: &DescAxisData,
    sess: AxisSession,
) -> Result<MatchFlow, WalkError>
where
    Owner: MatcherServicePort,
    T: SyntaxTreeServicePort,
{
    let DescPlanInit::Ready(plan) = decode_desc_plan(session_svc, entry, spec, sess.exec())? else {
        return session::finish_axis(session_svc, run, &sess, AxisStep::More);
    };
    let MatchKeyProbe::Present(wanted_hash) = keyed_extract::eval_key_hash(
        session_svc,
        run.step.source,
        plan.owner_bound,
        plan.property,
    )?
    else {
        return session::finish_axis(session_svc, run, &sess, AxisStep::More);
    };
    let tag = DescIndexTag {
        owner: RootNode::Bound(entry.owner_node),
        edge: spec.edge_id,
    };
    let sel = if plan.cacheable == Flag::Raised {
        session_svc.state.desc_index.select(&tag)?
    } else {
        select_ephemeral_desc_slot(session_svc)?
    };
    let expected_gen = if plan.cacheable == Flag::Lowered || sel.hit == Flag::Lowered {
        build_desc_index(session_svc, run, sel.idx.0, tag, spec, &plan, &sess)?
    } else {
        session_svc
            .state
            .desc_index
            .slots
            .get(sel.idx.0)
            .map_or(0, |slot| slot.build_gen)
    };
    let probe = DescProbeState {
        dslot: sel.idx.0,
        expected_gen,
        wanted_hash,
    };
    probe::eval_desc_keyed_lazy(session_svc, run, probe, tag, spec, &plan, sess)
}
