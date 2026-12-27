//! Canonical O(1) subtree-sharded `skip_mask`-pruned keyed descendant (`contains`) executor.

use super::super::constants::UNRESOLVED_FI;
use super::super::interface::MatcherServicePort;
use super::super::types::{
    AxisEval, AxisStep, BuildOpenFrame, Cand, CollectKeysBase, DescDfsStep, EndFrame, HashedKey,
    KeyCacheTarget, MatchFlow, MatchKeyProbe, NO_ANC_PARENT, NO_OWNER_IDX, NO_STOP_REGION,
    PendingNestedCand, StopScopeKey,
};
use super::descendant_keyed_index::{BuildScratchMarks, ShardLookup};
use super::{MatcherSessionService, cache, descendant, keyed_extract, local};
use crate::direct_match::concepts::vm_ir::ops::DescAxisData;
use crate::direct_match::concepts::vm_ir::schema::{AncScope, AxisExec, DescAncDepth, SibKeyMode};
use crate::direct_match::schema::{BoundSlot, NodeIdentity};
use crate::direct_walk::schema::AncestorFrame;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_tree::interface::SyntaxTreeServicePort;
use ryo_language::walk::concepts::syntax_tree::schema::NodeFacts;
use ryo_language::{Count, Flag};
use ryo_plan::pattern_plan::types::MatchProperty;

pub(super) mod euler;
mod probe;
#[cfg(test)]
mod tests;

/// Entrypoint owner node and resolved byte-offset bounds for `exec_desc_keyed`.
#[derive(Clone, Copy)]
pub(super) struct DescKeyedEntry<Node> {
    /// Subtree root AST node owning the descendant query.
    pub(super) owner_node: Node,
    /// Cached facts of `owner_node`.
    pub(super) owner_facts: NodeFacts,
    /// Minimum allowed `span.start` byte offset for probe filtering.
    pub(super) min_end_req: u32,
    /// Maximum allowed `span.start` byte offset for probe filtering.
    pub(super) max_start_allowed: u32,
}

/// Decoded keyed-descendant execution parameters unpacked from `SibKeyMode` and owner context.
pub(super) struct DescKeyedPlan<Node> {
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
    /// Raised when execution semantics depend on exact grammar preorder (`First`, `Last`).
    pub(super) order_sensitive: Flag,
    /// Minimum allowed `span.start` byte offset for probe filtering.
    pub(super) min_end_req: u32,
    /// Maximum allowed `span.start` byte offset for probe filtering.
    pub(super) max_start_allowed: u32,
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
pub(super) struct BuildSweepSpec {
    /// Target slot index in `DescKeyCache::slots`.
    pub(super) dslot: usize,
    /// Expected monotonic build generation for `slots[dslot]`.
    pub(super) build_gen: u64,
    /// Raised when `anc_pool` chains must be materialized lazily for matching candidates.
    pub(super) track_anc_pool: Flag,
    /// Depth bound for `anc_pool` materialization (`Bounded(1)` avoids deep ancestor chains).
    pub(super) anc_depth: DescAncDepth,
    /// Raised when `extra_ancestors` must be maintained during `KeyedNested` sub-program runs.
    pub(super) track_anc_frames: Flag,
    /// Raised when `anc_count_queries` is non-empty.
    pub(super) track_counts: Flag,
    /// Length of `anc_count_queries`.
    pub(super) query_len: usize,
    /// Raised when `spec.stops` is non-empty.
    pub(super) has_stops: Flag,
    /// Base watermark in `build_dfs_stack`.
    pub(super) dfs_base: usize,
    /// Base watermark in `build_open_stack`.
    pub(super) open_base: usize,
    /// Base watermark in `build_abs_counts`.
    pub(super) abs_base: usize,
    /// Base watermark in `build_links`.
    pub(super) links_base: usize,
    /// Base watermark in `build_multi_heads`.
    pub(super) heads_base: usize,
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
    let order_sensitive = if matches!(exec, AxisExec::StreamFirst | AxisExec::CollectLast) {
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
        order_sensitive,
        min_end_req: entry.min_end_req,
        max_start_allowed: entry.max_start_allowed,
    }))
}

/// Resolve the structural `StopScopeKey` isolating non-stop owners from crossing `spec.stops`.
fn resolve_stop_scope<Owner, T>(
    session_svc: &MatcherSessionService<'_, Owner, T>,
    spec: &DescAxisData,
    owner_facts: NodeFacts,
    base_ancestors: &[AncestorFrame<T::Node>],
    extra_ancestors: &[AncestorFrame<T::Node>],
) -> StopScopeKey
where
    Owner: MatcherServicePort,
    T: SyntaxTreeServicePort,
{
    if spec.stops.is_empty()
        || descendant::stops_contain(&spec.stops, owner_facts.kind) == Flag::Raised
    {
        return StopScopeKey::WholeFile;
    }
    if let Some(frame) = extra_ancestors
        .iter()
        .rev()
        .find(|anc| descendant::stops_contain(&spec.stops, anc.kind) == Flag::Raised)
        .or_else(|| {
            base_ancestors
                .iter()
                .rev()
                .find(|anc| descendant::stops_contain(&spec.stops, anc.kind) == Flag::Raised)
        })
    {
        let facts = session_svc.tree.node(frame.node);
        return StopScopeKey::InsideStop(NodeIdentity {
            start: facts.span.start,
            end: facts.span.end,
            kind: facts.kind,
        });
    }
    StopScopeKey::TopLevel
}

/// Candidate descriptor bundled for `index_desc_candidate`.
#[derive(Clone, Copy)]
struct DescCandEntry<Node> {
    /// Matched descendant AST node handle.
    node: Node,
    /// Cached node facts.
    facts: NodeFacts,
    /// Shard-local preorder `enter` ordinal.
    enter: u32,
    /// Active stop region for this candidate.
    stop_region: u32,
}

/// Borrowed execution stage for `descendant_keyed.rs`.
pub(super) struct DescendantKeyedStage<'m, S> {
    /// Borrowed matcher session service.
    pub(super) svc: &'m mut S,
}

impl<Owner, T> DescendantKeyedStage<'_, MatcherSessionService<'_, Owner, T>>
where
    Owner: MatcherServicePort,
    T: SyntaxTreeServicePort,
{
    /// Extract key hash(es) for one matching descendant candidate node and record them in `cfg.dslot`.
    fn index_desc_candidate(
        &mut self,
        axis: &mut AxisEval<'_, '_, '_, T::Node>,
        cfg: BuildSweepSpec,
        cand_entry: DescCandEntry<T::Node>,
        plan: &DescKeyedPlan<T::Node>,
    ) -> Result<(), WalkError> {
        let cand = Cand::Node {
            node: cand_entry.node,
            facts: cand_entry.facts,
            fi: UNRESOLVED_FI,
        };
        if plan.key_is_root == Flag::Raised {
            let bound = local::make_bound_slot(plan.sibling, cand);
            if let MatchKeyProbe::Present(key_hash) =
                keyed_extract::eval_key_hash(self.svc, axis.run.step.source, bound, plan.property)?
            {
                let cand_idx = self.svc.state.desc_index.append_materialized_cand(
                    cfg,
                    cand_entry.node,
                    cand_entry.facts.span.start.0,
                    cand_entry.enter,
                )?;
                self.svc.state.desc_index.record_desc_key_hash(
                    cfg.dslot,
                    key_hash,
                    cand_entry.stop_region,
                    cand_idx,
                )?;
            }
            return Ok(());
        }
        let pending_idx = self.svc.state.desc_index.pending_nested.len();
        self.svc
            .state
            .desc_index
            .pending_nested
            .push(PendingNestedCand {
                dslot: cfg.dslot,
                track_anc_pool: cfg.track_anc_pool,
                anc_depth: cfg.anc_depth,
                track_counts: cfg.track_counts,
                query_len: cfg.query_len,
                open_base: cfg.open_base,
                abs_base: cfg.abs_base,
                node: cand_entry.node,
                start: cand_entry.facts.span.start.0,
                enter: cand_entry.enter,
                materialized: NO_OWNER_IDX,
            });
        let saved_slots = self.svc.state.slots.len();
        let saved_anc_pool = self.svc.state.anc_pool.len();
        let depth = self.svc.state.cont_depth.0;
        self.svc.state.set_reg(axis.sess.dst, cand);
        let frame_slot = self
            .svc
            .state
            .conts
            .get_mut(depth)
            .ok_or(WalkError::Library)?;
        *frame_slot = EndFrame::CollectKeys {
            target: KeyCacheTarget::Descendant,
            base_slot_len: Count(saved_slots),
            sibling: plan.sibling,
            property: plan.property,
            idx: Count(pending_idx),
            kslot: Count(cfg.dslot),
            stop_region: cand_entry.stop_region,
            build_gen: cfg.build_gen,
        };
        let end_slot = self
            .svc
            .state
            .cont_end_pc
            .get_mut(depth)
            .ok_or(WalkError::Library)?;
        *end_slot = axis.sess.end_pc;
        self.svc.state.cont_depth = Count(depth + 1);
        let prev_ckb = self.svc.state.collect_keys_base;
        self.svc.state.collect_keys_base = CollectKeysBase::Active(Count(saved_slots));
        let exec_res =
            super::dispatch::DispatchStage { svc: self.svc }.exec_ops(axis.run, axis.sess.sub_pc);
        self.svc.state.collect_keys_base = prev_ckb;
        self.svc.state.cont_depth = Count(depth);
        self.svc.state.truncate_slots(saved_slots);
        self.svc.state.unwind_anc_pool(saved_anc_pool);
        self.svc
            .state
            .desc_index
            .truncate_pending_nested(pending_idx);
        match exec_res? {
            MatchFlow::Continue | MatchFlow::Stop => Ok(()),
        }
    }

    /// Pop and unwind the top open DFS frame when leaving a subtree during `sweep_subtree_for_desc_index`.
    fn leave_sweep_frame(
        &mut self,
        axis: &mut AxisEval<'_, '_, '_, T::Node>,
        cfg: BuildSweepSpec,
        next_enter: u32,
    ) -> Result<u32, WalkError> {
        let popped = self.svc.state.desc_index.pop_open_frame(
            cfg,
            next_enter,
            axis.run.anc_count_queries,
        )?;
        if cfg.track_anc_frames == Flag::Raised && axis.run.step.extra_ancestors.pop().is_none() {
            return Err(WalkError::Library);
        }
        if cfg.track_counts == Flag::Raised {
            cache::anc_counts_sub_kind(
                &mut self.svc.state.anc_query_counts,
                axis.run.anc_count_queries,
                popped.kind,
            )?;
        }
        Ok(popped.prev_stop)
    }

    /// Push children of `node` onto `build_dfs_stack` and push its open frame onto `build_open_stack`.
    fn enter_sweep_children(
        &mut self,
        axis: &mut AxisEval<'_, '_, '_, T::Node>,
        cfg: BuildSweepSpec,
        frame: BuildOpenFrame<T::Node>,
    ) -> Result<(), WalkError> {
        let node = frame.node;
        let kind = frame.kind;
        self.svc
            .state
            .desc_index
            .build_dfs_stack
            .push(DescDfsStep::Leave);
        let node_base = self.svc.state.nodes_buf.len();
        self.svc.tree.children(node, &mut self.svc.state.nodes_buf);
        let node_end = self.svc.state.nodes_buf.len();
        if let Some(children) = self.svc.state.nodes_buf.get(node_base..node_end) {
            self.svc
                .state
                .desc_index
                .build_dfs_stack
                .extend(children.iter().rev().copied().map(DescDfsStep::Enter));
        }
        self.svc.state.truncate_nodes_buf(node_base);
        self.svc
            .state
            .desc_index
            .push_open_frame(cfg, frame, axis.run.anc_count_queries)?;
        if cfg.track_anc_frames == Flag::Raised {
            axis.run
                .step
                .extra_ancestors
                .push(AncestorFrame { node, kind });
        }
        if cfg.track_counts == Flag::Raised {
            cache::anc_counts_add_kind(
                &mut self.svc.state.anc_query_counts,
                axis.run.anc_count_queries,
                kind,
            )?;
        }
        Ok(())
    }

    /// Single-pass `skip_mask`-pruned iterative DFS over `owner_node`'s subtree, sealing CSR buckets.
    pub(super) fn sweep_subtree_for_desc_index(
        &mut self,
        axis: &mut AxisEval<'_, '_, '_, T::Node>,
        cfg: BuildSweepSpec,
        owner_node: T::Node,
        owner_facts: NodeFacts,
        spec: &DescAxisData,
        plan: &DescKeyedPlan<T::Node>,
    ) -> Result<(), WalkError> {
        let descend_into_stops = if cfg.has_stops == Flag::Raised
            && descendant::stops_contain(&spec.stops, owner_facts.kind) == Flag::Raised
        {
            Flag::Raised
        } else {
            Flag::Lowered
        };
        self.svc
            .state
            .desc_index
            .build_dfs_stack
            .push(DescDfsStep::Enter(owner_node));
        let mut next_enter = 0_u32;
        let mut cur_stop = NO_STOP_REGION;
        while self.svc.state.desc_index.build_dfs_stack.len() > cfg.dfs_base {
            let step = self
                .svc
                .state
                .desc_index
                .build_dfs_stack
                .pop()
                .ok_or(WalkError::Library)?;
            match step {
                DescDfsStep::Leave => {
                    cur_stop = self.leave_sweep_frame(axis, cfg, next_enter)?;
                }
                DescDfsStep::Enter(node) => {
                    let is_root = next_enter == 0;
                    let kind = if is_root {
                        owner_facts.kind
                    } else {
                        self.svc.tree.node_kind(node)
                    };
                    let is_stop = cfg.has_stops == Flag::Raised
                        && descendant::stops_contain(&spec.stops, kind) == Flag::Raised;
                    let matches_cand = !is_root
                        && !is_stop
                        && local::kind_filter_matches(&spec.kinds, kind) == Flag::Raised;
                    let blocked_by_stop =
                        !is_root && is_stop && descend_into_stops == Flag::Lowered;
                    let may_descend = !blocked_by_stop
                        && spec.skip_mask[kind] == Flag::Lowered
                        && self.svc.tree.is_leaf(node) == Flag::Lowered;
                    if !matches_cand && !may_descend {
                        continue;
                    }
                    let enter_u32 = next_enter;
                    next_enter = next_enter.checked_add(1).ok_or(WalkError::Library)?;
                    let node_start = if matches_cand {
                        let facts = self.svc.tree.node(node);
                        self.index_desc_candidate(
                            axis,
                            cfg,
                            DescCandEntry {
                                node,
                                facts,
                                enter: enter_u32,
                                stop_region: cur_stop,
                            },
                            plan,
                        )?;
                        facts.span.start.0
                    } else if is_root {
                        owner_facts.span.start.0
                    } else {
                        self.svc.tree.node(node).span.start.0
                    };
                    if !may_descend {
                        continue;
                    }
                    let next_stop = if is_stop { enter_u32 } else { cur_stop };
                    self.enter_sweep_children(
                        axis,
                        cfg,
                        BuildOpenFrame {
                            node,
                            start: node_start,
                            enter: enter_u32,
                            kind,
                            anc_pool_idx: NO_ANC_PARENT,
                            child_stop: next_stop,
                            prev_stop: cur_stop,
                            owner_idx: NO_OWNER_IDX,
                            abs_off: 0,
                        },
                    )?;
                    cur_stop = next_stop;
                }
            }
        }
        self.svc
            .state
            .desc_index
            .seal_owner_index(cfg.dslot, next_enter)?;
        euler::DescBucketSealer {
            cache: &mut self.svc.state.desc_index,
        }
        .seal_desc_buckets(cfg.dslot, cfg.heads_base, cfg.links_base)
    }

    /// Populate `desc_index.slots[dslot]` via ONE `skip_mask`-pruned sweep of `owner_node`'s subtree.
    fn build_desc_index(
        &mut self,
        axis: &mut AxisEval<'_, '_, '_, T::Node>,
        dslot: usize,
        owner_node: T::Node,
        owner_facts: NodeFacts,
        spec: &DescAxisData,
        plan: &DescKeyedPlan<T::Node>,
    ) -> Result<u64, WalkError> {
        let query_len = axis.run.anc_count_queries.len();
        let build_gen = self.svc.state.desc_index.init_desc_index_slot(dslot)?;
        let marks = BuildScratchMarks {
            dfs: self.svc.state.desc_index.build_dfs_stack.len(),
            open: self.svc.state.desc_index.build_open_stack.len(),
            abs_counts: self.svc.state.desc_index.build_abs_counts.len(),
            frame_abs: self.svc.state.desc_index.build_frame_abs.len(),
            links: self.svc.state.desc_index.build_links.len(),
            heads: self.svc.state.desc_index.build_multi_heads.len(),
        };
        let track_counts = if query_len == 0 {
            Flag::Lowered
        } else {
            self.svc
                .state
                .desc_index
                .build_abs_counts
                .resize(marks.abs_counts + query_len, 0);
            Flag::Raised
        };
        let saved_base = axis.run.step.base_ancestors;
        let anc_save_start = self.svc.state.anc_save.len();
        let saved_extra_len = axis.run.step.extra_ancestors.len();
        if saved_extra_len > 0 {
            self.svc
                .state
                .anc_save
                .extend_from_slice(axis.run.step.extra_ancestors);
            axis.run.step.extra_ancestors.clear();
        }
        let saved_counts_pos = self.svc.state.save_anc_counts();
        axis.run.step.base_ancestors = &[];
        self.svc.state.anc_query_counts.fill(0);
        let cfg = BuildSweepSpec {
            dslot,
            build_gen,
            track_anc_pool: if spec.anc == AncScope::Track && spec.anc_depth != DescAncDepth::None {
                Flag::Raised
            } else {
                Flag::Lowered
            },
            anc_depth: spec.anc_depth,
            track_anc_frames: if plan.key_is_root == Flag::Lowered {
                Flag::Raised
            } else {
                Flag::Lowered
            },
            track_counts,
            query_len,
            has_stops: if spec.stops.is_empty() {
                Flag::Lowered
            } else {
                Flag::Raised
            },
            dfs_base: marks.dfs,
            open_base: marks.open,
            abs_base: marks.abs_counts,
            links_base: marks.links,
            heads_base: marks.heads,
        };
        let build_res =
            self.sweep_subtree_for_desc_index(axis, cfg, owner_node, owner_facts, spec, plan);
        self.svc.state.desc_index.release_build_scratch(marks);
        axis.run.step.base_ancestors = saved_base;
        axis.run.step.extra_ancestors.clear();
        if saved_extra_len > 0 {
            if let Some(restored) = self
                .svc
                .state
                .anc_save
                .get(anc_save_start..anc_save_start + saved_extra_len)
            {
                axis.run.step.extra_ancestors.extend_from_slice(restored);
            }
            self.svc.state.truncate_anc_save(anc_save_start);
        }
        let restore_res = self.svc.state.restore_anc_counts(saved_counts_pos);
        if let Some(idx_slot) = self.svc.state.desc_index.slots.get_mut(dslot) {
            let was_one = idx_slot.build_depth == 1;
            idx_slot.build_depth = idx_slot.build_depth.saturating_sub(1);
            if was_one {
                self.svc.state.desc_index.active_pinned =
                    self.svc.state.desc_index.active_pinned.saturating_sub(1);
            }
        }
        build_res?;
        restore_res?;
        Ok(build_gen)
    }

    /// Execute a keyed descendant (`contains`) axis via the subtree-sharded `skip_mask`-pruned index.
    pub(super) fn exec_desc_keyed(
        &mut self,
        axis: &mut AxisEval<'_, '_, '_, T::Node>,
        entry: DescKeyedEntry<T::Node>,
        spec: &DescAxisData,
    ) -> Result<MatchFlow, WalkError> {
        let DescPlanInit::Ready(plan) = decode_desc_plan(self.svc, entry, spec, axis.sess.exec())?
        else {
            return super::session::SessionStage { svc: self.svc }
                .finish_axis(axis, AxisStep::More);
        };
        if spec.skip_mask[entry.owner_facts.kind] == Flag::Raised {
            return super::session::SessionStage { svc: self.svc }
                .finish_axis(axis, AxisStep::More);
        }
        let MatchKeyProbe::Present(wanted_hash) = keyed_extract::eval_key_hash(
            self.svc,
            axis.run.step.source,
            plan.owner_bound,
            plan.property,
        )?
        else {
            return super::session::SessionStage { svc: self.svc }
                .finish_axis(axis, AxisStep::More);
        };
        let scope = resolve_stop_scope(
            self.svc,
            spec,
            entry.owner_facts,
            axis.run.step.base_ancestors,
            axis.run.step.extra_ancestors,
        );
        let hit = match self.svc.state.desc_index.lookup_existing_shard(
            spec.edge_id,
            scope,
            entry.owner_node,
            entry.owner_facts,
            axis.run.step.base_ancestors,
            axis.run.step.extra_ancestors,
        )? {
            ShardLookup::Empty => {
                return super::session::SessionStage { svc: self.svc }
                    .finish_axis(axis, AxisStep::More);
            }
            ShardLookup::Hit(hit) => hit,
            ShardLookup::Miss => {
                if descendant::check_desc_needles(
                    self.svc,
                    axis.run,
                    entry.owner_facts,
                    spec,
                    entry.min_end_req,
                    entry.max_start_allowed,
                )? == Flag::Lowered
                {
                    return super::session::SessionStage { svc: self.svc }
                        .finish_axis(axis, AxisStep::More);
                }
                let dslot = self
                    .svc
                    .state
                    .desc_index
                    .alloc_shard(spec.edge_id, scope, entry.owner_node, entry.owner_facts)?
                    .0;
                let build_gen = self.build_desc_index(
                    axis,
                    dslot,
                    entry.owner_node,
                    entry.owner_facts,
                    spec,
                    &plan,
                )?;
                let ShardLookup::Hit(hit) = self
                    .svc
                    .state
                    .desc_index
                    .root_shard_lookup(dslot, build_gen)?
                else {
                    return super::session::SessionStage { svc: self.svc }
                        .finish_axis(axis, AxisStep::More);
                };
                hit
            }
        };
        let probe = DescProbeState {
            dslot: hit.dslot,
            expected_gen: hit.build_gen,
            wanted_hash,
            owner_enter: hit.owner_enter,
            owner_exit: hit.owner_exit,
            owner_region: hit.owner_region,
            owner_abs_off: hit.owner_abs_off,
        };
        if plan.reverse_last == Flag::Raised {
            probe::DescProbeStage { svc: self.svc }
                .eval_desc_keyed_lazy_with::<probe::ReverseDescScan>(axis, probe, spec, &plan)
        } else {
            probe::DescProbeStage { svc: self.svc }
                .eval_desc_keyed_lazy_with::<probe::ForwardDescScan>(axis, probe, spec, &plan)
        }
    }
}
