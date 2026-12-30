//! Descendant (`contains`) axis adapter with grammar `skip_mask`, `Outside` stops, and needle pre-filters.

use super::super::constants::UNRESOLVED_FI;
use super::super::interface::MatcherServicePort;
use super::super::schema::{AncDelta, AxisStep, BoundSlotLookup, DescCtx, DescWorkItem, MatchFlow};
use super::super::types::{AxisEval, Cand, DescKeyedEntry, DescSpanWindow, VmRun};
use super::{MatcherSessionService, anc_counts, local};
use crate::direct_match::concepts::vm_ir::schema::{DynNeedleTarget, NeedleSlot, SibKeyMode};
use crate::direct_match::concepts::vm_ops::schema::{DescAxisData, DescLowerBound, DescUpperBound};
use crate::direct_walk::schema::AncestorFrame;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_tree::interface::SyntaxTreeServicePort;
use ryo_language::walk::concepts::syntax_tree::schema::{NodeFacts, TokenSelection};
use ryo_language::{ByteSpan, Count, Flag, Offset};
use ryo_plan::pattern_plan::types::MatchElement;

impl<Owner, T> MatcherSessionService<'_, Owner, T>
where
    Owner: MatcherServicePort,
    T: SyntaxTreeServicePort,
{
    /// Resolve lower/upper byte-offset pruning bounds from bound capture slots.
    fn resolve_desc_bounds(&self, facts: NodeFacts, spec: &DescAxisData) -> DescSpanWindow {
        let min_end_req = match spec.min_bound {
            DescLowerBound::Unbounded => 0_u32,
            DescLowerBound::AfterStart(slot) => match self.state.find_slot_for_pruning(slot) {
                BoundSlotLookup::Found(bound) => bound.start.0.saturating_add(1),
                BoundSlotLookup::Absent => 0_u32,
            },
            DescLowerBound::AtLeastStart(slot) => match self.state.find_slot_for_pruning(slot) {
                BoundSlotLookup::Found(bound) => bound.start.0,
                BoundSlotLookup::Absent => 0_u32,
            },
            DescLowerBound::AtLeastEnd(slot) => match self.state.find_slot_for_pruning(slot) {
                BoundSlotLookup::Found(bound) => bound.end.0,
                BoundSlotLookup::Absent => 0_u32,
            },
        };
        let max_start_allowed = match spec.max_bound {
            DescUpperBound::Unbounded => u32::MAX,
            DescUpperBound::BeforeStart(slot) => match self.state.find_slot_for_pruning(slot) {
                BoundSlotLookup::Found(bound) => {
                    let Some(prev) = bound.start.0.checked_sub(1) else {
                        return DescSpanWindow::Empty;
                    };
                    prev
                }
                BoundSlotLookup::Absent => u32::MAX,
            },
            DescUpperBound::AtMostStart(slot) => match self.state.find_slot_for_pruning(slot) {
                BoundSlotLookup::Found(bound) => bound.start.0,
                BoundSlotLookup::Absent => u32::MAX,
            },
            DescUpperBound::BeforeEnd(slot) => match self.state.find_slot_for_pruning(slot) {
                BoundSlotLookup::Found(bound) => {
                    let Some(prev) = bound.end.0.checked_sub(1) else {
                        return DescSpanWindow::Empty;
                    };
                    prev
                }
                BoundSlotLookup::Absent => u32::MAX,
            },
        };
        if facts.span.end.0 < min_end_req
            || facts.span.start.0 > max_start_allowed
            || min_end_req > max_start_allowed.saturating_add(1)
        {
            return DescSpanWindow::Empty;
        }
        DescSpanWindow::Window {
            min_end_req: Offset(min_end_req),
            max_start_allowed: Offset(max_start_allowed),
        }
    }

    /// Evaluate static and dynamic needle pre-filters before entering descendant DFS.
    pub(super) fn check_desc_needles(
        &self,
        run: &VmRun<'_, '_, T::Node>,
        facts: NodeFacts,
        spec: &DescAxisData,
        min_end_req: Offset,
        max_start_allowed: Offset,
    ) -> Result<Flag, WalkError> {
        if let NeedleSlot::At(idx) = spec.needles_idx {
            let needles = run
                .prog
                .needles
                .get(usize::from(idx))
                .ok_or(WalkError::Library)?;
            if local::needles_ok(needles, local::slice_of(run.step.source, facts.span)?)
                == Flag::Lowered
            {
                return Ok(Flag::Lowered);
            }
        }
        let (needle_slot, clamp_upper) = match spec.dyn_needle {
            DynNeedleTarget::Absent => return Ok(Flag::Raised),
            DynNeedleTarget::Root(slot) => (slot, Flag::Raised),
            DynNeedleTarget::Nested(slot) => (slot, Flag::Lowered),
        };
        if let BoundSlotLookup::Found(bound) = self.state.find_slot_for_pruning(needle_slot) {
            let needle = local::slice_of(
                run.step.source,
                ByteSpan {
                    start: bound.start,
                    end: bound.end,
                },
            )?;
            if !needle.0.is_empty() {
                let lo = facts.span.start.0.max(min_end_req.0);
                let hi = if clamp_upper == Flag::Raised {
                    match u32::try_from(needle.0.len()) {
                        Ok(needle_len) => facts
                            .span
                            .end
                            .0
                            .min(max_start_allowed.0.saturating_add(needle_len)),
                        Err(_) => facts.span.end.0,
                    }
                } else {
                    facts.span.end.0
                };
                if lo > hi {
                    return Ok(Flag::Lowered);
                }
                let hay = local::slice_of(
                    run.step.source,
                    ByteSpan {
                        start: Offset(lo),
                        end: Offset(hi),
                    },
                )?;
                if memchr::memmem::find(hay.0, needle.0).is_none() {
                    return Ok(Flag::Lowered);
                }
            }
        }
        Ok(Flag::Raised)
    }

    /// Push direct children of `node` onto `desc_stack` in reverse order for exact preorder traversal.
    #[inline]
    pub(super) fn push_children_reversed(&mut self, node: T::Node) {
        let node_base = Count(self.state.nodes_buf.0.len());
        self.tree.children(node, &mut self.state.nodes_buf);
        let node_end = self.state.nodes_buf.0.len();
        if let Some(children) = self.state.nodes_buf.0.get(node_base.0..node_end) {
            self.state
                .desc_stack
                .extend(children.iter().rev().copied().map(DescWorkItem::Visit));
        }
        self.state.truncate_nodes_buf(node_base);
    }

    /// Evaluate direct lexical tokens of `owner_frame` during descendant DFS.
    fn desc_dfs_tokens(
        &mut self,
        axis: &mut AxisEval<'_, '_, '_, T::Node>,
        owner_frame: AncestorFrame<T::Node>,
        dctx: &DescCtx<'_>,
    ) -> Result<AxisStep, WalkError> {
        let tok_base = self.load_toks(axis.run.step, owner_frame.node, dctx.selection);
        let tok_end = self.state.toks_buf.0.len();
        let mut step_out = AxisStep::More;
        for idx in tok_base.0..tok_end {
            let Some(&tok) = self.state.toks_buf.0.get(idx) else {
                break;
            };
            if tok.span.end < dctx.min_end_req || tok.span.start > dctx.max_start_allowed {
                continue;
            }
            if local::kind_filter_matches(dctx.kinds, tok.kind) == Flag::Lowered {
                continue;
            }
            let res = self.step_cand(
                axis,
                Cand::Token {
                    owner: owner_frame,
                    token: tok,
                    fi: Count(idx - tok_base.0),
                    pos: Count(idx - tok_base.0),
                },
            )?;
            if res != AxisStep::More {
                step_out = res;
                break;
            }
        }
        self.state.truncate_toks_buf(tok_base);
        Ok(step_out)
    }

    /// Inspect one strict descendant node when matching `MatchElement::Node` only.
    #[inline]
    fn desc_visit_node_only(
        &mut self,
        axis: &mut AxisEval<'_, '_, '_, T::Node>,
        child: T::Node,
        dctx: &DescCtx<'_>,
    ) -> Result<AxisStep, WalkError> {
        let child_kind = self.tree.node_kind(child);
        if local::stops_contain(dctx.stops, child_kind) == Flag::Raised {
            return Ok(AxisStep::More);
        }
        let child_leaf = self.tree.is_leaf(child);
        if child_leaf == Flag::Raised || dctx.skip_mask[child_kind] == Flag::Raised {
            if local::kind_filter_matches(dctx.kinds, child_kind) == Flag::Raised {
                let child_facts = self.tree.node(child);
                if child_facts.span.end < dctx.min_end_req
                    || child_facts.span.start > dctx.max_start_allowed
                {
                    return Ok(AxisStep::More);
                }
                return self.step_cand(
                    axis,
                    Cand::Node {
                        node: child,
                        facts: child_facts,
                        fi: UNRESOLVED_FI,
                    },
                );
            }
            return Ok(AxisStep::More);
        }
        let child_facts = self.tree.node(child);
        if child_facts.span.end < dctx.min_end_req
            || child_facts.span.start > dctx.max_start_allowed
        {
            return Ok(AxisStep::More);
        }
        if local::kind_filter_matches(dctx.kinds, child_facts.kind) == Flag::Raised {
            let res = self.step_cand(
                axis,
                Cand::Node {
                    node: child,
                    facts: child_facts,
                    fi: UNRESOLVED_FI,
                },
            )?;
            if res != AxisStep::More {
                return Ok(res);
            }
        }
        axis.run.step.extra_ancestors.push(AncestorFrame {
            node: child,
            kind: child_facts.kind,
        });
        anc_counts::anc_counts_add_kind(
            &mut self.state.anc_query_counts,
            axis.run.anc_count_queries,
            child_facts.kind,
        )?;
        self.state.desc_stack.push(DescWorkItem::Leave);
        self.push_children_reversed(child);
        Ok(AxisStep::More)
    }

    /// Inspect one strict descendant node when matching tokens or mixed elements.
    #[inline]
    fn desc_visit_mixed(
        &mut self,
        axis: &mut AxisEval<'_, '_, '_, T::Node>,
        child: T::Node,
        dctx: &DescCtx<'_>,
    ) -> Result<AxisStep, WalkError> {
        let child_facts = self.tree.node(child);
        if child_facts.span.end < dctx.min_end_req
            || child_facts.span.start > dctx.max_start_allowed
        {
            return Ok(AxisStep::More);
        }
        if local::stops_contain(dctx.stops, child_facts.kind) == Flag::Raised {
            return Ok(AxisStep::More);
        }
        if dctx.element != MatchElement::Token
            && local::kind_filter_matches(dctx.kinds, child_facts.kind) == Flag::Raised
        {
            let res = self.step_cand(
                axis,
                Cand::Node {
                    node: child,
                    facts: child_facts,
                    fi: UNRESOLVED_FI,
                },
            )?;
            if res != AxisStep::More {
                return Ok(res);
            }
        }
        let is_leaf = self.tree.is_leaf(child);
        let owner_frame = AncestorFrame {
            node: child,
            kind: child_facts.kind,
        };
        axis.run.step.extra_ancestors.push(owner_frame);
        anc_counts::anc_counts_add_kind(
            &mut self.state.anc_query_counts,
            axis.run.anc_count_queries,
            owner_frame.kind,
        )?;
        self.state.desc_stack.push(DescWorkItem::Leave);
        let tok_base = self.load_toks(axis.run.step, owner_frame.node, dctx.selection);
        let tok_end = self.state.toks_buf.0.len();
        let mut tok_step = AxisStep::More;
        for idx in tok_base.0..tok_end {
            let Some(&tok) = self.state.toks_buf.0.get(idx) else {
                break;
            };
            if tok.span.end < dctx.min_end_req || tok.span.start > dctx.max_start_allowed {
                continue;
            }
            if local::kind_filter_matches(dctx.kinds, tok.kind) == Flag::Lowered {
                continue;
            }
            tok_step = self.step_cand(
                axis,
                Cand::Token {
                    owner: owner_frame,
                    token: tok,
                    fi: Count(idx - tok_base.0),
                    pos: Count(idx - tok_base.0),
                },
            )?;
            if tok_step != AxisStep::More {
                break;
            }
        }
        self.state.truncate_toks_buf(tok_base);
        if tok_step != AxisStep::More {
            return Ok(tok_step);
        }
        if is_leaf == Flag::Lowered {
            self.push_children_reversed(child);
        }
        Ok(AxisStep::More)
    }

    /// Iterative preorder depth-first descendant walk pruned by `skip_mask`, `stops`, and byte-offset bounds.
    fn desc_dfs(
        &mut self,
        axis: &mut AxisEval<'_, '_, '_, T::Node>,
        root: T::Node,
        facts: NodeFacts,
        dctx: &DescCtx<'_>,
    ) -> Result<AxisStep, WalkError> {
        let is_leaf = self.tree.is_leaf(root);
        if dctx.element == MatchElement::Node && is_leaf == Flag::Raised {
            return Ok(AxisStep::More);
        }
        let saved_extra_len = axis.run.step.extra_ancestors.len();
        let saved_counts_pos = self.state.save_anc_counts();
        let stack_base = Count(self.state.desc_stack.len());
        let owner_frame = AncestorFrame {
            node: root,
            kind: facts.kind,
        };
        axis.run.step.extra_ancestors.push(owner_frame);
        let mut res = anc_counts::anc_counts_add_kind(
            &mut self.state.anc_query_counts,
            axis.run.anc_count_queries,
            owner_frame.kind,
        )
        .map(|()| AxisStep::More);
        if matches!(res, Ok(AxisStep::More)) && dctx.element != MatchElement::Node {
            res = self.desc_dfs_tokens(axis, owner_frame, dctx);
        }
        if matches!(res, Ok(AxisStep::More)) && is_leaf == Flag::Lowered {
            self.push_children_reversed(owner_frame.node);
            while self.state.desc_stack.len() > stack_base.0
                && let Some(item) = self.state.desc_stack.pop()
            {
                let step = match item {
                    DescWorkItem::Leave => {
                        if let Some(popped) = axis.run.step.extra_ancestors.pop() {
                            anc_counts::anc_counts_sub_kind(
                                &mut self.state.anc_query_counts,
                                axis.run.anc_count_queries,
                                popped.kind,
                            )
                            .map(|()| AxisStep::More)
                        } else {
                            Ok(AxisStep::More)
                        }
                    }
                    DescWorkItem::Visit(child) => {
                        if dctx.element == MatchElement::Node {
                            self.desc_visit_node_only(axis, child, dctx)
                        } else {
                            self.desc_visit_mixed(axis, child, dctx)
                        }
                    }
                };
                if !matches!(step, Ok(AxisStep::More)) {
                    res = step;
                    break;
                }
            }
        }
        axis.run.step.extra_ancestors.truncate(saved_extra_len);
        let restore_res = self.state.restore_anc_counts(saved_counts_pos);
        self.state.truncate_desc_stack(stack_base);
        let step = res?;
        restore_res?;
        Ok(step)
    }

    /// Fast-path flat span-token scan when descendant traversal needs only leaf tokens without ancestors.
    fn exec_desc_flat_tokens(
        &mut self,
        axis: &mut AxisEval<'_, '_, '_, T::Node>,
        node: T::Node,
        facts: NodeFacts,
        spec: &DescAxisData,
        dctx: &DescCtx<'_>,
    ) -> Result<AxisStep, WalkError> {
        let tok_base = Count(self.state.toks_buf.0.len());
        self.tree
            .span_tokens(node, facts.span, dctx.selection, &mut self.state.toks_buf);
        let tok_end = self.state.toks_buf.0.len();
        let owner_frame = AncestorFrame {
            node,
            kind: facts.kind,
        };
        let mut step_out = AxisStep::More;
        for idx in tok_base.0..tok_end {
            let Some(&tok) = self.state.toks_buf.0.get(idx) else {
                break;
            };
            if tok.span.end < dctx.min_end_req || tok.span.start > dctx.max_start_allowed {
                continue;
            }
            if local::kind_filter_matches(&spec.kinds, tok.kind) == Flag::Lowered {
                continue;
            }
            step_out = self.step_cand(
                axis,
                Cand::Token {
                    owner: owner_frame,
                    token: tok,
                    fi: Count(idx - tok_base.0),
                    pos: Count(idx - tok_base.0),
                },
            )?;
            if step_out != AxisStep::More {
                break;
            }
        }
        self.state.truncate_toks_buf(tok_base);
        Ok(step_out)
    }

    /// Execute a descendant (`contains`) axis step.
    pub(super) fn exec_desc_axis(
        &mut self,
        axis: &mut AxisEval<'_, '_, '_, T::Node>,
        owner: Cand<T::Node>,
        spec: &DescAxisData,
    ) -> Result<MatchFlow, WalkError> {
        let Cand::Node { node, facts, .. } = owner else {
            return self.finish_axis(axis, AxisStep::More);
        };
        let DescSpanWindow::Window {
            min_end_req,
            max_start_allowed,
        } = self.resolve_desc_bounds(facts, spec)
        else {
            return self.finish_axis(axis, AxisStep::More);
        };
        if !matches!(spec.key_mode, SibKeyMode::Unkeyed) {
            return self.exec_desc_keyed(
                axis,
                DescKeyedEntry {
                    owner_node: node,
                    owner_facts: facts,
                    min_end_req,
                    max_start_allowed,
                },
                spec,
            );
        }
        if self.check_desc_needles(axis.run, facts, spec, min_end_req, max_start_allowed)?
            == Flag::Lowered
        {
            return self.finish_axis(axis, AxisStep::More);
        }
        let dctx = DescCtx {
            element: spec.element,
            kinds: &spec.kinds,
            selection: TokenSelection::from(&spec.tok_scope),
            stops: &spec.stops,
            skip_mask: *spec.skip_mask,
            min_end_req,
            max_start_allowed,
        };
        if spec.flat_tokens == Flag::Raised {
            let res = self.exec_desc_flat_tokens(axis, node, facts, spec, &dctx)?;
            return self.finish_axis(axis, res);
        }
        axis.sess.anc_delta = AncDelta::Pushed {
            saved_extra_len: Count(axis.run.step.extra_ancestors.len()),
        };
        let res = self.desc_dfs(axis, node, facts, &dctx)?;
        self.finish_axis(axis, res)
    }
}
