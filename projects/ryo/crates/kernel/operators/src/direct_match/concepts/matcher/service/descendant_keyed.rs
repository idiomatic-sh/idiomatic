//! Canonical O(1) subtree-sharded `skip_mask`-pruned keyed descendant (`contains`) executor.

use super::super::constants::UNRESOLVED_FI;
use super::super::interface::MatcherServicePort;
use super::super::types::{
    AxisEval, AxisStep, BuildOpenFrame, Cand, CandMatSpec, CollectKeysBase, DescDfsStep, EndFrame,
    KeyCacheTarget, MatchFlow, MatchKeyProbe, NO_ANC_PARENT, NO_OWNER_IDX, NO_STOP_REGION,
    PendingNestedCand, RootNode, StopScopeKey,
};
use super::descendant_keyed_index::{BuildScratchMarks, ShardLookup};
use super::{MatcherSessionService, cache, descendant, keyed_extract, local};
use crate::direct_match::concepts::vm_ir::ops::DescAxisData;
use crate::direct_match::concepts::vm_ir::schema::{AncScope, DescAncDepth};
use crate::direct_match::schema::MatcherObserver;
use crate::direct_walk::schema::AncestorFrame;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_tree::interface::SyntaxTreeServicePort;
use ryo_language::walk::concepts::syntax_tree::schema::NodeFacts;
use ryo_language::{Count, Flag};

mod escalate;
pub(super) mod euler;
mod probe;
mod shards;
mod stop_scope;
#[cfg(test)]
mod tests;

pub(super) use self::escalate::{BuildSweepSpec, DescKeyedEntry};
use self::escalate::{DescKeyedPlan, DescPlanInit, DescProbeState, decode_desc_plan};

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

/// Swept-node DFS traversal cursor tracking preorder entry IDs and enclosing stop-region IDs.
#[derive(Clone, Copy)]
struct SweepCursor {
    /// Next preorder enter timestamp to assign.
    next_enter: u32,
    /// Enclosing stop-region timestamp (or `NO_STOP_REGION`).
    cur_stop: u32,
}

/// Request parameters for building a new structural descendant index slot in `build_desc_index`.
#[derive(Clone, Copy)]
pub(super) struct BuildIndexReq<Node> {
    /// Target shard slot index in `DescKeyCache::slots`.
    pub(super) dslot: usize,
    /// Shard registry edge-list index in `DescKeyCache::edge_lists`.
    pub(super) edge_idx: usize,
    /// Exact tree depth of `owner_node`.
    pub(super) root_depth: u32,
    /// Stop-scope partition for this shard.
    pub(super) scope: StopScopeKey,
    /// Structural root node of the shard being built.
    pub(super) owner_node: Node,
    /// Pre-fetched facts of `owner_node`.
    pub(super) owner_facts: NodeFacts,
}

/// Node entry payload bundled for `enter_sweep_node`.
#[derive(Clone, Copy)]
struct SweepEnterNode<Node> {
    /// Current AST node being entered in DFS preorder.
    node: Node,
    /// Pre-fetched facts of the shard root node.
    owner_facts: NodeFacts,
    /// Current DFS preorder and stop-region cursor.
    cursor: SweepCursor,
}

/// Resolve the immediate parent node of the deepest ancestor frame (if any).
fn parent_of_ancestors<Node>(
    base_ancestors: &[AncestorFrame<Node>],
    extra_ancestors: &[AncestorFrame<Node>],
    total_anc: usize,
) -> Result<RootNode<Node>, WalkError>
where
    Node: Copy,
{
    if total_anc == 0 {
        return Ok(RootNode::Unset);
    }
    match euler::ancestor_at(base_ancestors, extra_ancestors, total_anc - 1) {
        euler::AncAt::Frame(par) => Ok(RootNode::Bound(par.node)),
        euler::AncAt::Absent => Err(WalkError::Library),
    }
}

/// Borrowed execution stage for `descendant_keyed.rs`.
pub(super) struct DescendantKeyedStage<'m, S> {
    /// Borrowed matcher session service.
    pub(super) svc: &'m mut S,
}

impl<Owner, T, O> DescendantKeyedStage<'_, MatcherSessionService<'_, Owner, T, O>>
where
    Owner: MatcherServicePort,
    T: SyntaxTreeServicePort,
    O: MatcherObserver,
{
    /// Extract key hash(es) for one matching descendant candidate node and record them in `cfg.mat.dslot`.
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
                    cfg.mat,
                    cand_entry.node,
                    cand_entry.facts.span.start.0,
                    cand_entry.enter,
                )?;
                self.svc.state.desc_index.record_desc_key_hash(
                    cfg.mat.dslot,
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
                mat: cfg.mat,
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
            kslot: Count(cfg.mat.dslot),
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
        if cfg.track_anc_frames == Flag::Raised {
            let extra_popped = axis
                .run
                .step
                .extra_ancestors
                .pop()
                .ok_or(WalkError::Library)?;
            if extra_popped.node != popped.node || extra_popped.kind != popped.kind {
                return Err(WalkError::Library);
            }
            if cfg.mat.track_counts == Flag::Raised {
                cache::anc_counts_sub_kind(
                    &mut self.svc.state.anc_query_counts,
                    axis.run.anc_count_queries,
                    popped.kind,
                )?;
            }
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
            if cfg.mat.track_counts == Flag::Raised {
                cache::anc_counts_add_kind(
                    &mut self.svc.state.anc_query_counts,
                    axis.run.anc_count_queries,
                    kind,
                )?;
            }
        }
        Ok(())
    }

    /// Process one `DescDfsStep::Enter(node)` during `sweep_subtree_for_desc_index`, returning the updated cursor.
    fn enter_sweep_node(
        &mut self,
        axis: &mut AxisEval<'_, '_, '_, T::Node>,
        cfg: BuildSweepSpec,
        enter: SweepEnterNode<T::Node>,
        spec: &DescAxisData,
        plan: &DescKeyedPlan<T::Node>,
    ) -> Result<SweepCursor, WalkError> {
        let SweepEnterNode {
            node,
            owner_facts,
            mut cursor,
        } = enter;
        let descend_into_stops =
            if cfg.has_stops == Flag::Raised && cfg.scope == StopScopeKey::WholeFile {
                Flag::Raised
            } else {
                Flag::Lowered
            };
        let is_root = cursor.next_enter == 0;
        let kind = if is_root {
            owner_facts.kind
        } else {
            self.svc.tree.node_kind(node)
        };
        let is_stop = cfg.has_stops == Flag::Raised
            && descendant::stops_contain(&spec.stops, kind) == Flag::Raised;
        let matches_cand =
            !is_root && !is_stop && local::kind_filter_matches(&spec.kinds, kind) == Flag::Raised;
        let blocked_by_stop = !is_root && is_stop && descend_into_stops == Flag::Lowered;
        let may_descend = !blocked_by_stop
            && spec.skip_mask[kind] == Flag::Lowered
            && self.svc.tree.is_leaf(node) == Flag::Lowered;
        let rel_depth = self
            .svc
            .state
            .desc_index
            .build_open_stack
            .len()
            .checked_sub(cfg.mat.open_base)
            .ok_or(WalkError::Library)?;
        let node_depth = cfg
            .root_depth
            .checked_add(u32::try_from(rel_depth).ok().ok_or(WalkError::Library)?)
            .ok_or(WalkError::Library)?;
        let reclaim_check = !is_root
            && shards::EdgeShardReclaimer {
                cache: &mut self.svc.state.desc_index,
                edge_idx: cfg.edge_idx,
            }
            .has_other_active_shards()
                == Flag::Raised;
        if !matches_cand && !may_descend && !reclaim_check {
            return Ok(cursor);
        }
        let facts = if is_root {
            owner_facts
        } else {
            self.svc.tree.node(node)
        };
        if reclaim_check {
            shards::EdgeShardReclaimer {
                cache: &mut self.svc.state.desc_index,
                edge_idx: cfg.edge_idx,
            }
            .reclaim_superseded_node(cfg.mat.dslot, node, facts, node_depth)?;
        }
        if !matches_cand && !may_descend {
            return Ok(cursor);
        }
        let enter_u32 = cursor.next_enter;
        cursor.next_enter = cursor.next_enter.checked_add(1).ok_or(WalkError::Library)?;
        if matches_cand {
            self.index_desc_candidate(
                axis,
                cfg,
                DescCandEntry {
                    node,
                    facts,
                    enter: enter_u32,
                    stop_region: cursor.cur_stop,
                },
                plan,
            )?;
        }
        if !may_descend {
            return Ok(cursor);
        }
        let next_stop = if is_stop { enter_u32 } else { cursor.cur_stop };
        self.enter_sweep_children(
            axis,
            cfg,
            BuildOpenFrame {
                node,
                start: facts.span.start,
                end: facts.span.end,
                depth: node_depth,
                enter: enter_u32,
                kind,
                anc_pool_idx: NO_ANC_PARENT,
                child_stop: next_stop,
                prev_stop: cursor.cur_stop,
                owner_idx: NO_OWNER_IDX,
                abs_off: 0,
            },
        )?;
        cursor.cur_stop = next_stop;
        Ok(cursor)
    }

    /// Single-pass `skip_mask`-pruned iterative DFS over `owner_node`'s subtree, sealing CSR + MST buckets.
    pub(super) fn sweep_subtree_for_desc_index(
        &mut self,
        axis: &mut AxisEval<'_, '_, '_, T::Node>,
        cfg: BuildSweepSpec,
        owner_node: T::Node,
        owner_facts: NodeFacts,
        spec: &DescAxisData,
        plan: &DescKeyedPlan<T::Node>,
    ) -> Result<(), WalkError> {
        self.svc
            .state
            .desc_index
            .build_dfs_stack
            .push(DescDfsStep::Enter(owner_node));
        let mut cursor = SweepCursor {
            next_enter: 0_u32,
            cur_stop: NO_STOP_REGION,
        };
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
                    cursor.cur_stop = self.leave_sweep_frame(axis, cfg, cursor.next_enter)?;
                }
                DescDfsStep::Enter(node) => {
                    cursor = self.enter_sweep_node(
                        axis,
                        cfg,
                        SweepEnterNode {
                            node,
                            owner_facts,
                            cursor,
                        },
                        spec,
                        plan,
                    )?;
                }
            }
        }
        self.svc
            .state
            .desc_index
            .seal_root_exit(cfg.mat.dslot, cursor.next_enter)?;
        euler::DescBucketSealer {
            cache: &mut self.svc.state.desc_index,
            dslot: cfg.mat.dslot,
            heads_base: cfg.heads_base,
        }
        .seal_desc_buckets(cfg.links_base)
    }

    /// Populate `desc_index.slots[req.dslot]` via ONE `skip_mask`-pruned sweep preserving full enclosing ancestors.
    pub(super) fn build_desc_index(
        &mut self,
        axis: &mut AxisEval<'_, '_, '_, T::Node>,
        req: BuildIndexReq<T::Node>,
        spec: &DescAxisData,
        plan: &DescKeyedPlan<T::Node>,
    ) -> Result<u64, WalkError> {
        let query_len = axis.run.anc_count_queries.len();
        let build_gen = self.svc.state.desc_index.init_desc_index_slot(req.dslot)?;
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
        let saved_extra_len = axis.run.step.extra_ancestors.len();
        let saved_counts_pos = self.svc.state.save_anc_counts();
        let cfg = BuildSweepSpec {
            mat: CandMatSpec {
                dslot: req.dslot,
                track_anc_pool: if spec.anc == AncScope::Track
                    && spec.anc_depth != DescAncDepth::None
                {
                    Flag::Raised
                } else {
                    Flag::Lowered
                },
                anc_depth: spec.anc_depth,
                track_counts,
                query_len,
                open_base: marks.open,
                abs_base: marks.abs_counts,
            },
            edge_idx: req.edge_idx,
            build_gen,
            root_depth: req.root_depth,
            scope: req.scope,
            track_anc_frames: if plan.key_is_root == Flag::Lowered {
                Flag::Raised
            } else {
                Flag::Lowered
            },
            has_stops: if spec.stops.is_empty() {
                Flag::Lowered
            } else {
                Flag::Raised
            },
            dfs_base: marks.dfs,
            links_base: marks.links,
            heads_base: marks.heads,
        };
        let build_res = self.sweep_subtree_for_desc_index(
            axis,
            cfg,
            req.owner_node,
            req.owner_facts,
            spec,
            plan,
        );
        self.svc.state.desc_index.release_build_scratch(marks);
        let extra_balanced =
            if build_res.is_ok() && axis.run.step.extra_ancestors.len() != saved_extra_len {
                axis.run.step.extra_ancestors.truncate(saved_extra_len);
                Err(WalkError::Library)
            } else {
                axis.run.step.extra_ancestors.truncate(saved_extra_len);
                Ok(())
            };
        let restore_res = self.svc.state.restore_anc_counts(saved_counts_pos);
        let unpin_res = self.svc.state.desc_index.unpin_slot(req.dslot);
        build_res?;
        extra_balanced?;
        restore_res?;
        unpin_res?;
        Ok(build_gen)
    }

    /// Resolve an existing structural shard or build (possibly escalated) a new one for `entry`.
    fn resolve_or_build_shard(
        &mut self,
        axis: &mut AxisEval<'_, '_, '_, T::Node>,
        entry: DescKeyedEntry<T::Node>,
        spec: &DescAxisData,
        plan: &DescKeyedPlan<T::Node>,
        scope: StopScopeKey,
    ) -> Result<ShardLookup, WalkError> {
        let existing = shards::ShardDirectory {
            cache: &mut self.svc.state.desc_index,
            edge: spec.edge_id,
            scope,
        }
        .lookup_existing(
            self.svc.tree,
            entry.owner_node,
            entry.owner_facts,
            axis.run.step.base_ancestors,
            axis.run.step.extra_ancestors,
        )?;
        if !matches!(existing, ShardLookup::Miss) {
            return Ok(existing);
        }
        if descendant::check_desc_needles(
            self.svc,
            axis.run,
            entry.owner_facts,
            spec,
            entry.min_end_req,
            entry.max_start_allowed,
        )? == Flag::Lowered
        {
            return Ok(ShardLookup::Empty);
        }
        let total_anc = axis
            .run
            .step
            .base_ancestors
            .len()
            .saturating_add(axis.run.step.extra_ancestors.len());
        let (desired_jump, expansion_exp) = shards::ShardDirectory {
            cache: &mut self.svc.state.desc_index,
            edge: spec.edge_id,
            scope,
        }
        .plan_escalation_jump(
            entry.owner_node,
            entry.owner_facts,
            total_anc,
            axis.run.orig_base,
        );
        let actual_jump = escalate::clamp_escalation_jump(
            axis.run.step.base_ancestors,
            axis.run.step.extra_ancestors,
            spec,
            scope,
            desired_jump,
        );
        if actual_jump > 0 {
            return escalate::ShardEscalator {
                svc: self.svc,
                scope,
                actual_jump,
                expansion_exp,
            }
            .build_escalated_shard(axis, entry, spec, plan);
        }
        let parent_node = parent_of_ancestors(
            axis.run.step.base_ancestors,
            axis.run.step.extra_ancestors,
            total_anc,
        )?;
        let root_depth_u32 = u32::try_from(total_anc).ok().ok_or(WalkError::Library)?;
        let alloc = shards::ShardDirectory {
            cache: &mut self.svc.state.desc_index,
            edge: spec.edge_id,
            scope,
        }
        .alloc_shard(
            entry.owner_node,
            entry.owner_facts,
            root_depth_u32,
            parent_node,
            expansion_exp,
        )?;
        let build_gen = self.build_desc_index(
            axis,
            BuildIndexReq {
                dslot: alloc.dslot,
                edge_idx: alloc.edge_idx,
                root_depth: root_depth_u32,
                scope,
                owner_node: entry.owner_node,
                owner_facts: entry.owner_facts,
            },
            spec,
            plan,
        )?;
        shards::ShardDirectory {
            cache: &mut self.svc.state.desc_index,
            edge: spec.edge_id,
            scope,
        }
        .root_lookup(alloc.dslot, build_gen)
    }

    /// Execute a keyed descendant (`contains`) axis via the structural subtree-sharded `skip_mask`-pruned index.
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
        let scope = stop_scope::StopScopeResolver {
            cache: &mut self.svc.state.desc_index,
            edge: spec.edge_id,
        }
        .resolve(
            self.svc.tree,
            &spec.stops,
            entry.owner_facts,
            axis.run.step.base_ancestors,
            axis.run.step.extra_ancestors,
        )?;
        let ShardLookup::Hit(hit) = self.resolve_or_build_shard(axis, entry, spec, &plan, scope)?
        else {
            return super::session::SessionStage { svc: self.svc }
                .finish_axis(axis, AxisStep::More);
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
