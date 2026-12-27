//! Canonical O(1) hash-indexed keyed descendant (`contains`) executor backed by `DescKeyCache`.

use super::super::constants::UNRESOLVED_FI;
use super::super::interface::MatcherServicePort;
use super::super::types::{
    AxisSession, AxisStep, CachedAncNode, CachedDescNode, Cand, CollectKeysBase, DescIndexTag,
    DescKeyIndex, DescWorkItem, EndFrame, HashedKey, KeyCacheTarget, MatchFlow, MatchKeyProbe,
    NO_ANC_PARENT, RootNode, SiblingBucket, SlotLookup, VmRun,
};
use super::{MatcherSessionService, cache, descendant, dispatch, keyed_extract, local, session};
use crate::direct_match::concepts::vm_ir::ops::DescAxisData;
use crate::direct_match::concepts::vm_ir::schema::{AncScope, AxisExec, DescAncDepth, SibKeyMode};
use crate::direct_match::schema::{BoundSlot, NodeIdentity};
use crate::direct_walk::schema::AncestorFrame;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_tree::interface::SyntaxTreeServicePort;
use ryo_language::walk::concepts::syntax_tree::schema::NodeFacts;
use ryo_language::{Count, Flag};
use ryo_plan::pattern_plan::types::MatchProperty;

mod probe;
#[cfg(test)]
mod tests;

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
    /// Raised for reverse-order `CollectLast` bucket iteration.
    pub(super) reverse_last: Flag,
    /// Minimum allowed `span.end` byte offset for probe filtering.
    pub(super) min_end_req: u32,
    /// Maximum allowed `span.start` byte offset for probe filtering.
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
        reverse_last,
        min_end_req: entry.min_end_req,
        max_start_allowed: entry.max_start_allowed,
    }))
}

/// Reset and pin `desc_index.slots[dslot]` for a new cacheable descendant index build, returning its `build_gen`.
fn init_desc_index_slot<Owner, T>(
    session_svc: &mut MatcherSessionService<'_, Owner, T>,
    dslot: usize,
    tag: DescIndexTag<T::Node>,
) -> u64
where
    Owner: MatcherServicePort,
    T: SyntaxTreeServicePort,
{
    session_svc.state.desc_index.next_gen = session_svc.state.desc_index.next_gen.wrapping_add(1);
    let build_gen = session_svc.state.desc_index.next_gen;
    if let Some(idx_slot) = session_svc.state.desc_index.slots.get_mut(dslot) {
        let newly_pinned = idx_slot.build_depth == 0;
        idx_slot.tag = tag;
        idx_slot.cands.clear();
        idx_slot.anc_pool.clear();
        idx_slot.cand_anc_counts.clear();
        idx_slot.buckets.clear();
        idx_slot.multi_bucket_keys.clear();
        idx_slot.build_gen = build_gen;
        idx_slot.build_depth = idx_slot.build_depth.saturating_add(1);
        if newly_pinned {
            session_svc.state.desc_index.active_pinned =
                session_svc.state.desc_index.active_pinned.saturating_add(1);
            if session_svc.state.desc_index.active_pinned > session_svc.state.desc_index.peak_pinned
            {
                session_svc.state.desc_index.peak_pinned =
                    session_svc.state.desc_index.active_pinned;
            }
        }
    }
    build_gen
}

/// Append one parent-linked ancestor frame into `desc_index.slots[dslot].anc_pool` in O(1).
fn push_anc_pool_node<Owner, T>(
    session_svc: &mut MatcherSessionService<'_, Owner, T>,
    dslot: usize,
    frame: AncestorFrame<T::Node>,
    parent: u32,
) -> Result<u32, WalkError>
where
    Owner: MatcherServicePort,
    T: SyntaxTreeServicePort,
{
    let idx_slot = session_svc
        .state
        .desc_index
        .slots
        .get_mut(dslot)
        .ok_or(WalkError::Library)?;
    let Ok(head) = u32::try_from(idx_slot.anc_pool.len()) else {
        return Err(WalkError::Library);
    };
    if head == NO_ANC_PARENT {
        return Err(WalkError::Library);
    }
    idx_slot.anc_pool.push(CachedAncNode { frame, parent });
    Ok(head)
}

/// Sort one multi-entry hash bucket ascending by `(span.start, cand_idx)` so binary search is unconditional.
fn sort_bucket_by_start<Node>(bucket: &mut SiblingBucket, cands: &[CachedDescNode<Node>]) {
    if let SiblingBucket::Many(list) = bucket {
        list.sort_unstable_by_key(|cand_idx| {
            let start = cands
                .get(cand_idx.0)
                .map_or(u32::MAX, |cand| cand.facts.span.start.0);
            (start, cand_idx.0)
        });
    }
}

/// Append one candidate descendant node with its O(1) parent-linked ancestor head and relative
/// `AncCountQuery` counts into `idx_slot`, incrementing `unsorted_starts` on out-of-order starts.
fn append_desc_cand<Node>(
    idx_slot: &mut DescKeyIndex<Node>,
    node: Node,
    facts: NodeFacts,
    anc_head: u32,
    rel_counts: &[u32],
    unsorted_starts: &mut u32,
) -> Count
where
    Node: Copy,
{
    let cand_idx = Count(idx_slot.cands.len());
    if let Some(prev) = idx_slot.cands.last()
        && facts.span.start < prev.facts.span.start
    {
        *unsorted_starts = unsorted_starts.saturating_add(1);
    }
    idx_slot.cands.push(CachedDescNode {
        node,
        facts,
        anc_head,
    });
    if !rel_counts.is_empty() {
        idx_slot.cand_anc_counts.extend_from_slice(rel_counts);
    }
    cand_idx
}

/// Indexing context threaded while populating one `DescKeyIndex` slot.
struct IndexNodeCtx<'a> {
    /// Destination slot index in `DescKeyCache`.
    dslot: usize,
    /// Monotonic build generation verifying `dslot` was not overwritten.
    build_gen: u64,
    /// Current relative `AncCountQuery` counts within this subtree.
    rel_counts: &'a [u32],
    /// Count of appended candidates whose start offset preceded the prior candidate.
    unsorted_starts: &'a mut u32,
}

/// Extract key hash(es) for one matching descendant candidate node and record them in `dslot`.
fn index_desc_candidate<Owner, T>(
    session_svc: &mut MatcherSessionService<'_, Owner, T>,
    run: &mut VmRun<'_, '_, T::Node>,
    ctx: &mut IndexNodeCtx<'_>,
    child_entry: (T::Node, NodeFacts),
    anc_head: u32,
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
            let idx_slot = session_svc
                .state
                .desc_index
                .slots
                .get_mut(ctx.dslot)
                .ok_or(WalkError::Library)?;
            let cand_idx = append_desc_cand(
                idx_slot,
                child,
                child_facts,
                anc_head,
                ctx.rel_counts,
                ctx.unsorted_starts,
            );
            keyed_extract::record_desc_key_hash(idx_slot, key_hash, cand_idx);
        }
        return Ok(());
    }
    let idx_slot = session_svc
        .state
        .desc_index
        .slots
        .get_mut(ctx.dslot)
        .ok_or(WalkError::Library)?;
    let cand_idx = append_desc_cand(
        idx_slot,
        child,
        child_facts,
        anc_head,
        ctx.rel_counts,
        ctx.unsorted_starts,
    );
    let saved_slots = session_svc.state.slots.len();
    let saved_anc_pool = session_svc.state.anc_pool.len();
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
    let prev_ckb = session_svc.state.collect_keys_base;
    session_svc.state.collect_keys_base = CollectKeysBase::Active(Count(saved_slots));
    let exec_res = dispatch::exec_ops(session_svc, run, sess.sub_pc);
    session_svc.state.collect_keys_base = prev_ckb;
    session_svc.state.cont_depth = Count(depth);
    session_svc.state.slots.truncate(saved_slots);
    session_svc.state.anc_pool.truncate(saved_anc_pool);
    match exec_res? {
        MatchFlow::Continue | MatchFlow::Stop => Ok(()),
    }
}

/// Mutable DFS tracking state threaded across `build_desc_index` steps.
struct DescBuildWalk {
    /// Destination slot index in `DescKeyCache`.
    dslot: usize,
    /// Monotonic build generation of `dslot`.
    build_gen: u64,
    /// Whether `anc_pool` links are recorded for this edge.
    track_anc_pool: Flag,
    /// Whether `extra_ancestors` frames are tracked during DFS.
    track_anc_frames: Flag,
    /// Whether `rel_counts` are tracked during DFS.
    track_rel_counts: Flag,
    /// Current relative `AncCountQuery` counts within this subtree.
    rel_counts: Vec<u32>,
    /// Count of appended candidates whose start offset preceded the prior candidate.
    unsorted_starts: u32,
    /// Current parent-linked head in `anc_pool`.
    cur_anc_head: u32,
}

/// Pop one tracked ancestor frame and decrement relative counts on `DescWorkItem::Leave`.
fn build_desc_index_leave<Owner, T>(
    session_svc: &mut MatcherSessionService<'_, Owner, T>,
    run: &mut VmRun<'_, '_, T::Node>,
    walk: &mut DescBuildWalk,
) -> Result<(), WalkError>
where
    Owner: MatcherServicePort,
    T: SyntaxTreeServicePort,
{
    if let Some(popped) = run.step.extra_ancestors.pop()
        && walk.track_rel_counts == Flag::Raised
    {
        cache::anc_counts_sub_kind(&mut walk.rel_counts, run.anc_count_queries, popped.kind);
        cache::anc_counts_sub_kind(
            &mut session_svc.state.anc_query_counts,
            run.anc_count_queries,
            popped.kind,
        );
    }
    if walk.cur_anc_head != NO_ANC_PARENT {
        let Ok(head_idx) = usize::try_from(walk.cur_anc_head) else {
            return Err(WalkError::Library);
        };
        walk.cur_anc_head = session_svc
            .state
            .desc_index
            .slots
            .get(walk.dslot)
            .and_then(|slot| slot.anc_pool.get(head_idx))
            .map_or(NO_ANC_PARENT, |node| node.parent);
    }
    Ok(())
}

/// Process one `DescWorkItem` during `build_desc_index`.
fn build_desc_index_step<Owner, T>(
    session_svc: &mut MatcherSessionService<'_, Owner, T>,
    run: &mut VmRun<'_, '_, T::Node>,
    item: DescWorkItem<T::Node>,
    walk: &mut DescBuildWalk,
    spec: &DescAxisData,
    plan: &DescKeyedPlan<T::Node>,
    sess: &AxisSession,
) -> Result<(), WalkError>
where
    Owner: MatcherServicePort,
    T: SyntaxTreeServicePort,
{
    match item {
        DescWorkItem::Leave => return build_desc_index_leave(session_svc, run, walk),
        DescWorkItem::Visit(child) => {
            let child_kind = session_svc.tree.node_kind(child);
            if descendant::stops_contain(&spec.stops, child_kind) == Flag::Raised {
                return Ok(());
            }
            let child_leaf = session_svc.tree.is_leaf(child);
            if child_leaf == Flag::Raised || spec.skip_mask[child_kind] == Flag::Raised {
                if local::kind_filter_matches(&spec.kinds, child_kind) == Flag::Raised {
                    let child_facts = session_svc.tree.node(child);
                    let mut ctx = IndexNodeCtx {
                        dslot: walk.dslot,
                        build_gen: walk.build_gen,
                        rel_counts: &walk.rel_counts,
                        unsorted_starts: &mut walk.unsorted_starts,
                    };
                    index_desc_candidate(
                        session_svc,
                        run,
                        &mut ctx,
                        (child, child_facts),
                        walk.cur_anc_head,
                        plan,
                        sess,
                    )?;
                }
                return Ok(());
            }
            let child_facts = session_svc.tree.node(child);
            if local::kind_filter_matches(&spec.kinds, child_facts.kind) == Flag::Raised {
                let mut ctx = IndexNodeCtx {
                    dslot: walk.dslot,
                    build_gen: walk.build_gen,
                    rel_counts: &walk.rel_counts,
                    unsorted_starts: &mut walk.unsorted_starts,
                };
                index_desc_candidate(
                    session_svc,
                    run,
                    &mut ctx,
                    (child, child_facts),
                    walk.cur_anc_head,
                    plan,
                    sess,
                )?;
            }
            if walk.track_anc_frames == Flag::Raised || walk.track_rel_counts == Flag::Raised {
                let child_frame = AncestorFrame {
                    node: child,
                    kind: child_facts.kind,
                };
                run.step.extra_ancestors.push(child_frame);
                if walk.track_anc_pool == Flag::Raised {
                    walk.cur_anc_head = push_anc_pool_node(
                        session_svc,
                        walk.dslot,
                        child_frame,
                        walk.cur_anc_head,
                    )?;
                }
                if walk.track_rel_counts == Flag::Raised {
                    cache::anc_counts_add_kind(
                        &mut walk.rel_counts,
                        run.anc_count_queries,
                        child_frame.kind,
                    )?;
                    cache::anc_counts_add_kind(
                        &mut session_svc.state.anc_query_counts,
                        run.anc_count_queries,
                        child_frame.kind,
                    )?;
                }
                session_svc.state.desc_stack.push(DescWorkItem::Leave);
            }
            descendant::push_children_reversed(session_svc, child);
        }
    }
    Ok(())
}

/// Seal any multi-entry buckets in `idx_slot` sorted ascending by `(span.start, cand_idx)`.
fn seal_out_of_order_buckets<Node>(idx_slot: &mut DescKeyIndex<Node>) {
    let cands = idx_slot.cands.as_slice();
    for &key_hash in &idx_slot.multi_bucket_keys {
        if let Some(bucket) = idx_slot.buckets.get_mut(&key_hash) {
            sort_bucket_by_start(bucket, cands);
        }
    }
}

/// Populate `desc_index.slots[dslot]` via one iterative preorder DFS over `plan.owner_node`,
/// storing an O(N) parent-linked ancestor tree and O(1)-incremental `AncCountQuery` counts,
/// and sealing every bucket sorted ascending by `span.start`.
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
    let build_gen = init_desc_index_slot(session_svc, dslot, tag);
    let saved_extra_len = run.step.extra_ancestors.len();
    let saved_counts_pos = cache::anc_counts_save(
        &session_svc.state.anc_query_counts,
        &mut session_svc.state.anc_query_save,
    );
    let stack_base = session_svc.state.desc_stack.len();
    let track_anc_pool = if spec.anc == AncScope::Track && spec.anc_depth != DescAncDepth::None {
        Flag::Raised
    } else {
        Flag::Lowered
    };
    let track_anc_frames = if spec.anc == AncScope::Track {
        Flag::Raised
    } else {
        Flag::Lowered
    };
    let track_rel_counts = if run.anc_count_queries.is_empty() {
        Flag::Lowered
    } else {
        Flag::Raised
    };
    let mut walk = DescBuildWalk {
        dslot,
        build_gen,
        track_anc_pool,
        track_anc_frames,
        track_rel_counts,
        rel_counts: if track_rel_counts == Flag::Raised {
            vec![0_u32; run.anc_count_queries.len()]
        } else {
            Vec::new()
        },
        unsorted_starts: 0,
        cur_anc_head: NO_ANC_PARENT,
    };
    let build_res = (|| -> Result<(), WalkError> {
        if walk.track_anc_frames == Flag::Raised || walk.track_rel_counts == Flag::Raised {
            let owner_frame = AncestorFrame {
                node: plan.owner_node,
                kind: plan.owner_facts.kind,
            };
            if walk.track_anc_frames == Flag::Raised {
                run.step.extra_ancestors.push(owner_frame);
            }
            if walk.track_anc_pool == Flag::Raised {
                walk.cur_anc_head =
                    push_anc_pool_node(session_svc, dslot, owner_frame, NO_ANC_PARENT)?;
            }
            if walk.track_rel_counts == Flag::Raised {
                cache::anc_counts_add_kind(
                    &mut walk.rel_counts,
                    run.anc_count_queries,
                    owner_frame.kind,
                )?;
                cache::anc_counts_add_kind(
                    &mut session_svc.state.anc_query_counts,
                    run.anc_count_queries,
                    owner_frame.kind,
                )?;
            }
        }
        descendant::push_children_reversed(session_svc, plan.owner_node);
        while session_svc.state.desc_stack.len() > stack_base
            && let Some(item) = session_svc.state.desc_stack.pop()
        {
            build_desc_index_step(session_svc, run, item, &mut walk, spec, plan, sess)?;
        }
        if walk.unsorted_starts > 0
            && let Some(idx_slot) = session_svc.state.desc_index.slots.get_mut(dslot)
        {
            seal_out_of_order_buckets(idx_slot);
        }
        Ok(())
    })();
    run.step.extra_ancestors.truncate(saved_extra_len);
    cache::anc_counts_restore(
        &mut session_svc.state.anc_query_counts,
        &mut session_svc.state.anc_query_save,
        saved_counts_pos,
    );
    descendant::release_desc_stack(&mut session_svc.state.desc_stack, stack_base);
    if let Some(idx_slot) = session_svc.state.desc_index.slots.get_mut(dslot) {
        let was_one = idx_slot.build_depth == 1;
        idx_slot.build_depth = idx_slot.build_depth.saturating_sub(1);
        if was_one {
            session_svc.state.desc_index.active_pinned =
                session_svc.state.desc_index.active_pinned.saturating_sub(1);
        }
    }
    build_res?;
    Ok(build_gen)
}

/// Execute a keyed descendant (`contains`) axis via the canonical O(1) non-evicting `DescKeyCache`.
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
        owner_id: NodeIdentity {
            start: entry.owner_facts.span.start,
            end: entry.owner_facts.span.end,
            kind: entry.owner_facts.kind,
        },
        edge: spec.edge_id,
    };
    let sel = session_svc.state.desc_index.select(&tag);
    let expected_gen = if sel.hit == Flag::Lowered {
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
    probe::eval_desc_keyed_lazy(session_svc, run, probe, spec, &plan, sess)
}
