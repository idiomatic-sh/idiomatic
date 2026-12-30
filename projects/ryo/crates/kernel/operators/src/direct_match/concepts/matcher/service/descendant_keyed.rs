//! Canonical O(1) subtree-sharded `skip_mask`-pruned keyed descendant (`contains`) executor.

use super::super::constants::UNRESOLVED_FI;
use super::super::interface::MatcherServicePort;
use super::super::schema::{
    AbsCountOff, AncCount, AxisStep, BuildGen, BuildOpenFrame, CandMatSpec, CollectKeysBase,
    DescDfsStep, EndFrame, KeyCacheTarget, MatchFlow, MatchKeyProbe, NO_ANC_PARENT, NO_OWNER_IDX,
    NO_STOP_REGION, PendingNestedCand, PreorderPos, RootNode, StopRegionId, StopScopeKey,
    TreeDepth,
};
use super::super::types::{
    AxisEval, BuildScratchMarks, BuildSweepSpec, Cand, DescKeyedEntry, DescKeyedPlan, DescPlanInit,
    DescProbeState,
};
use super::{
    AncAt, BuildIndexReq, DescCandEntry, EscalationPlan, EscalationTarget, MatcherSessionService,
    ShardLookup, SweepCursor, SweepEnterNode, anc_counts, descendant_keyed_escalate,
    descendant_keyed_euler, local,
};
use crate::direct_match::concepts::vm_ir::schema::{AncScope, DescAncDepth};
use crate::direct_match::concepts::vm_ops::schema::DescAxisData;
use crate::direct_walk::schema::AncestorFrame;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_tree::interface::SyntaxTreeServicePort;
use ryo_language::walk::concepts::syntax_tree::schema::NodeFacts;
use ryo_language::{Count, Flag};

/// Resolve the immediate parent node of the deepest ancestor frame (if any).
fn parent_of_ancestors<Node>(
    base_ancestors: &[AncestorFrame<Node>],
    extra_ancestors: &[AncestorFrame<Node>],
    total_anc: Count,
) -> Result<RootNode<Node>, WalkError>
where
    Node: Copy,
{
    if total_anc.0 == 0 {
        return Ok(RootNode::Unset);
    }
    match descendant_keyed_euler::ancestor_at(
        base_ancestors,
        extra_ancestors,
        Count(total_anc.0 - 1),
    ) {
        AncAt::Frame(par) => Ok(RootNode::Bound(par.node)),
        AncAt::Absent => Err(WalkError::Library),
    }
}

impl<Owner, T> MatcherSessionService<'_, Owner, T>
where
    Owner: MatcherServicePort,
    T: SyntaxTreeServicePort,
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
                self.eval_key_hash(axis.run.step.source, bound, plan.property)?
            {
                let cand_idx = self.state.desc_index.append_materialized_cand(
                    cfg.mat,
                    cand_entry.node,
                    cand_entry.facts.span.start,
                    cand_entry.enter,
                )?;
                self.state.desc_index.record_desc_key_hash(
                    cfg.mat.dslot,
                    key_hash,
                    cand_entry.stop_region,
                    cand_idx,
                )?;
            }
            return Ok(());
        }
        let pending_idx = Count(self.state.desc_index.pending_nested.len());
        self.state
            .desc_index
            .pending_nested
            .push(PendingNestedCand {
                mat: cfg.mat,
                node: cand_entry.node,
                start: cand_entry.facts.span.start,
                enter: cand_entry.enter,
                materialized: NO_OWNER_IDX,
            });
        let saved_slots = self.state.slots.len();
        let saved_anc_pool = Count(self.state.anc_pool.len());
        let depth = self.state.cont_depth;
        self.state.set_reg(axis.sess.dst, cand);
        let frame_slot = self
            .state
            .conts
            .get_mut(depth.0)
            .ok_or(WalkError::Library)?;
        *frame_slot = EndFrame::CollectKeys {
            target: KeyCacheTarget::Descendant,
            base_slot_len: saved_slots,
            sibling: plan.sibling,
            property: plan.property,
            idx: pending_idx,
            kslot: cfg.mat.dslot,
            stop_region: cand_entry.stop_region,
            build_gen: cfg.build_gen,
        };
        let end_slot = self
            .state
            .cont_end_pc
            .get_mut(depth.0)
            .ok_or(WalkError::Library)?;
        *end_slot = axis.sess.end_pc;
        self.state.cont_depth = Count(depth.0 + 1);
        let prev_ckb = self.state.collect_keys_base;
        self.state.collect_keys_base = CollectKeysBase::Active(saved_slots);
        let exec_res = self.exec_ops(axis.run, axis.sess.sub_pc);
        self.state.collect_keys_base = prev_ckb;
        self.state.cont_depth = depth;
        self.state.truncate_slots(saved_slots);
        self.state.unwind_anc_pool(saved_anc_pool);
        self.state.desc_index.truncate_pending_nested(pending_idx);
        match exec_res? {
            MatchFlow::Continue | MatchFlow::Stop => Ok(()),
        }
    }

    /// Pop and unwind the top open DFS frame when leaving a subtree during `sweep_subtree_for_desc_index`.
    fn leave_sweep_frame(
        &mut self,
        axis: &mut AxisEval<'_, '_, '_, T::Node>,
        cfg: BuildSweepSpec,
        next_enter: PreorderPos,
    ) -> Result<StopRegionId, WalkError> {
        let popped =
            self.state
                .desc_index
                .pop_open_frame(cfg, next_enter, axis.run.anc_count_queries)?;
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
                anc_counts::anc_counts_sub_kind(
                    &mut self.state.anc_query_counts,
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
        self.state
            .desc_index
            .build_dfs_stack
            .push(DescDfsStep::Leave);
        let node_base = Count(self.state.nodes_buf.0.len());
        self.tree.children(node, &mut self.state.nodes_buf);
        let node_end = self.state.nodes_buf.0.len();
        if let Some(children) = self.state.nodes_buf.0.get(node_base.0..node_end) {
            self.state
                .desc_index
                .build_dfs_stack
                .extend(children.iter().rev().copied().map(DescDfsStep::Enter));
        }
        self.state.truncate_nodes_buf(node_base);
        self.state
            .desc_index
            .push_open_frame(cfg, frame, axis.run.anc_count_queries)?;
        if cfg.track_anc_frames == Flag::Raised {
            axis.run
                .step
                .extra_ancestors
                .push(AncestorFrame { node, kind });
            if cfg.mat.track_counts == Flag::Raised {
                anc_counts::anc_counts_add_kind(
                    &mut self.state.anc_query_counts,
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
        let is_root = cursor.next_enter == PreorderPos(0);
        let kind = if is_root {
            owner_facts.kind
        } else {
            self.tree.node_kind(node)
        };
        let is_stop = cfg.has_stops == Flag::Raised
            && local::stops_contain(&spec.stops, kind) == Flag::Raised;
        let matches_cand =
            !is_root && !is_stop && local::kind_filter_matches(&spec.kinds, kind) == Flag::Raised;
        let blocked_by_stop = !is_root && is_stop && descend_into_stops == Flag::Lowered;
        let may_descend = !blocked_by_stop
            && spec.skip_mask[kind] == Flag::Lowered
            && self.tree.is_leaf(node) == Flag::Lowered;
        let rel_depth = self
            .state
            .desc_index
            .build_open_stack
            .len()
            .checked_sub(cfg.mat.open_base.0)
            .ok_or(WalkError::Library)?;
        let Ok(rel_depth_u32) = u32::try_from(rel_depth) else {
            return Err(WalkError::Library);
        };
        let node_depth = TreeDepth(
            cfg.root_depth
                .0
                .checked_add(rel_depth_u32)
                .ok_or(WalkError::Library)?,
        );
        let reclaim_check =
            !is_root && self.state.desc_index.has_other_active_shards(cfg.edge_idx) == Flag::Raised;
        if !matches_cand && !may_descend && !reclaim_check {
            return Ok(cursor);
        }
        let facts = if is_root {
            owner_facts
        } else {
            self.tree.node(node)
        };
        if reclaim_check {
            self.state.desc_index.reclaim_superseded_node(
                cfg.edge_idx,
                cfg.mat.dslot,
                node,
                facts,
                node_depth,
            )?;
        }
        if !matches_cand && !may_descend {
            return Ok(cursor);
        }
        let enter_pos = cursor.next_enter;
        cursor.next_enter = PreorderPos(
            cursor
                .next_enter
                .0
                .checked_add(1)
                .ok_or(WalkError::Library)?,
        );
        if matches_cand {
            self.index_desc_candidate(
                axis,
                cfg,
                DescCandEntry {
                    node,
                    facts,
                    enter: enter_pos,
                    stop_region: cursor.cur_stop,
                },
                plan,
            )?;
        }
        if !may_descend {
            return Ok(cursor);
        }
        let next_stop = if is_stop {
            StopRegionId(enter_pos.0)
        } else {
            cursor.cur_stop
        };
        self.enter_sweep_children(
            axis,
            cfg,
            BuildOpenFrame {
                node,
                start: facts.span.start,
                end: facts.span.end,
                depth: node_depth,
                enter: enter_pos,
                kind,
                anc_pool_idx: NO_ANC_PARENT,
                child_stop: next_stop,
                prev_stop: cursor.cur_stop,
                owner_idx: NO_OWNER_IDX,
                abs_off: AbsCountOff(0),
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
        self.state
            .desc_index
            .build_dfs_stack
            .push(DescDfsStep::Enter(owner_node));
        let mut cursor = SweepCursor {
            next_enter: PreorderPos(0),
            cur_stop: NO_STOP_REGION,
        };
        while self.state.desc_index.build_dfs_stack.len() > cfg.dfs_base.0 {
            let step = self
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
        self.state
            .desc_index
            .seal_root_exit(cfg.mat.dslot, cursor.next_enter)?;
        self.state
            .desc_index
            .seal_desc_buckets(cfg.mat.dslot, cfg.heads_base, cfg.links_base)
    }

    /// Populate `desc_index.slots[req.dslot]` via ONE `skip_mask`-pruned sweep preserving full enclosing ancestors.
    pub(super) fn build_desc_index(
        &mut self,
        axis: &mut AxisEval<'_, '_, '_, T::Node>,
        req: BuildIndexReq<T::Node>,
        spec: &DescAxisData,
        plan: &DescKeyedPlan<T::Node>,
    ) -> Result<BuildGen, WalkError> {
        let query_len = Count(axis.run.anc_count_queries.len());
        let build_gen = self.state.desc_index.init_desc_index_slot(req.dslot)?;
        let marks = BuildScratchMarks {
            dfs: Count(self.state.desc_index.build_dfs_stack.len()),
            open: Count(self.state.desc_index.build_open_stack.len()),
            abs_counts: Count(self.state.desc_index.build_abs_counts.len()),
            frame_abs: Count(self.state.desc_index.build_frame_abs.len()),
            links: Count(self.state.desc_index.build_links.len()),
            heads: Count(self.state.desc_index.build_multi_heads.len()),
        };
        let track_counts = if query_len.0 == 0 {
            Flag::Lowered
        } else {
            self.state
                .desc_index
                .build_abs_counts
                .resize(marks.abs_counts.0 + query_len.0, AncCount(0));
            Flag::Raised
        };
        let saved_extra_len = axis.run.step.extra_ancestors.len();
        let saved_counts_pos = self.state.save_anc_counts();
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
        self.state.desc_index.release_build_scratch(marks);
        let extra_balanced =
            if build_res.is_ok() && axis.run.step.extra_ancestors.len() != saved_extra_len {
                axis.run.step.extra_ancestors.truncate(saved_extra_len);
                Err(WalkError::Library)
            } else {
                axis.run.step.extra_ancestors.truncate(saved_extra_len);
                Ok(())
            };
        let restore_res = self.state.restore_anc_counts(saved_counts_pos);
        let unpin_res = self.state.desc_index.unpin_slot(req.dslot);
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
        let existing = self.lookup_existing_desc_shard(
            spec.edge_id,
            scope,
            entry.owner_node,
            entry.owner_facts,
            axis.run.step.base_ancestors,
            axis.run.step.extra_ancestors,
        )?;
        if !matches!(existing, ShardLookup::Miss) {
            return Ok(existing);
        }
        if self.check_desc_needles(
            axis.run,
            entry.owner_facts,
            spec,
            entry.min_end_req,
            entry.max_start_allowed,
        )? == Flag::Lowered
        {
            return Ok(ShardLookup::Empty);
        }
        let total_anc = Count(
            axis.run
                .step
                .base_ancestors
                .len()
                .saturating_add(axis.run.step.extra_ancestors.len()),
        );
        let EscalationPlan {
            desired_jump,
            expansion_exp,
        } = self.state.desc_index.plan_escalation_jump(
            spec.edge_id,
            scope,
            entry.owner_node,
            entry.owner_facts,
            total_anc,
            axis.run.orig_base,
        );
        let actual_jump = descendant_keyed_escalate::clamp_escalation_jump(
            axis.run.step.base_ancestors,
            axis.run.step.extra_ancestors,
            spec,
            scope,
            desired_jump,
        );
        if actual_jump.0 > 0 {
            return self.build_escalated_shard(
                axis,
                entry,
                spec,
                plan,
                EscalationTarget {
                    scope,
                    actual_jump,
                    expansion_exp,
                },
            );
        }
        let parent_node = parent_of_ancestors(
            axis.run.step.base_ancestors,
            axis.run.step.extra_ancestors,
            total_anc,
        )?;
        let Ok(root_depth_raw) = u32::try_from(total_anc.0) else {
            return Err(WalkError::Library);
        };
        let root_depth = TreeDepth(root_depth_raw);
        let alloc = self.state.desc_index.alloc_shard(
            spec.edge_id,
            scope,
            entry.owner_node,
            entry.owner_facts,
            root_depth,
            parent_node,
            expansion_exp,
        )?;
        let build_gen = self.build_desc_index(
            axis,
            BuildIndexReq {
                dslot: alloc.dslot,
                edge_idx: alloc.edge_idx,
                root_depth,
                scope,
                owner_node: entry.owner_node,
                owner_facts: entry.owner_facts,
            },
            spec,
            plan,
        )?;
        self.state
            .desc_index
            .root_shard_lookup(alloc.dslot, build_gen)
    }

    /// Execute a keyed descendant (`contains`) axis via the structural subtree-sharded `skip_mask`-pruned index.
    pub(super) fn exec_desc_keyed(
        &mut self,
        axis: &mut AxisEval<'_, '_, '_, T::Node>,
        entry: DescKeyedEntry<T::Node>,
        spec: &DescAxisData,
    ) -> Result<MatchFlow, WalkError> {
        let DescPlanInit::Ready(plan) = self.decode_desc_plan(entry, spec, axis.sess.exec())?
        else {
            return self.finish_axis(axis, AxisStep::More);
        };
        if spec.skip_mask[entry.owner_facts.kind] == Flag::Raised {
            return self.finish_axis(axis, AxisStep::More);
        }
        let MatchKeyProbe::Present(wanted_hash) =
            self.eval_key_hash(axis.run.step.source, plan.owner_bound, plan.property)?
        else {
            return self.finish_axis(axis, AxisStep::More);
        };
        let scope = self.resolve_stop_scope(
            spec.edge_id,
            &spec.stops,
            entry.owner_facts,
            axis.run.step.base_ancestors,
            axis.run.step.extra_ancestors,
        )?;
        let ShardLookup::Hit(hit) = self.resolve_or_build_shard(axis, entry, spec, &plan, scope)?
        else {
            return self.finish_axis(axis, AxisStep::More);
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
            self.eval_desc_keyed_lazy_rev(axis, probe, spec, &plan)
        } else {
            self.eval_desc_keyed_lazy_fwd(axis, probe, spec, &plan)
        }
    }
}
