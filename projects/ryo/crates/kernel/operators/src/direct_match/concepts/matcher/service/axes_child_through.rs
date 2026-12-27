//! Iterative zero-alloc `through` wrapper unwrapping split out of `axes_child.rs`.

use super::super::interface::MatcherServicePort;
use super::super::types::{AxisEval, AxisStep, Cand, ThroughWorkItem, VmRun};
use super::{MatcherSessionService, cache, local};
use crate::direct_match::concepts::vm_ir::ops::{CompiledChildThrough, CompiledWrapperBranch};
use crate::direct_match::concepts::vm_ir::schema::{AncScope, KindFilter, OpSpellingFilter};
use crate::direct_match::schema::MatcherObserver;
use crate::direct_walk::schema::AncestorFrame;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_tree::interface::SyntaxTreeServicePort;
use ryo_language::walk::concepts::syntax_tree::schema::{FieldChild, NodeFacts, NodeOperator};
use ryo_language::{Count, Flag};
use ryo_plan::pattern_plan::types::WrapperField;

/// Borrowed `through` traversal context shared across iterative wrapper steps.
#[derive(Clone, Copy)]
pub(super) struct ThroughCtx<'a> {
    /// Allowed target node kind filter.
    pub(super) kinds: &'a KindFilter,
    /// Compiled wrapper-unwrapping strategy.
    pub(super) through: &'a CompiledChildThrough,
    /// Whether ancestors must be pushed while unwrapping wrappers.
    pub(super) anc: AncScope,
    /// Field ordinal assigned to the top-level child entry.
    pub(super) field_idx: Count,
}

/// Bundled child node handle and cached facts passed through `through` unwrapping.
#[derive(Clone, Copy)]
pub(super) struct ChildNodeItem<Node> {
    /// AST node handle.
    pub(super) node: Node,
    /// Cached node facts.
    pub(super) facts: NodeFacts,
}

/// Test whether `node` satisfies a single `through` wrapper branch predicate without inner scans.
fn wrapper_branch_matches<Owner, T, O>(
    session_svc: &MatcherSessionService<'_, Owner, T, O>,
    run: &VmRun<'_, '_, T::Node>,
    node: T::Node,
    facts: NodeFacts,
    branch: &CompiledWrapperBranch,
) -> Result<Flag, WalkError>
where
    Owner: MatcherServicePort,
    T: SyntaxTreeServicePort,
    O: MatcherObserver,
{
    if !branch.tags.is_empty() {
        let NodeOperator::Present { kind, .. } = session_svc.tree.operator(node) else {
            return Ok(Flag::Lowered);
        };
        let mut tag_ok = Flag::Lowered;
        for &allowed_tag in &branch.tags {
            if allowed_tag == kind {
                tag_ok = Flag::Raised;
                break;
            }
        }
        if tag_ok == Flag::Lowered {
            return Ok(Flag::Lowered);
        }
    }
    if !matches!(branch.op_spellings, OpSpellingFilter::Any)
        || !branch.exclude_op_spellings.is_empty()
    {
        if matches!(branch.op_spellings, OpSpellingFilter::Impossible) {
            return Ok(Flag::Lowered);
        }
        let NodeOperator::Present { span, .. } = session_svc.tree.operator(node) else {
            return Ok(Flag::Lowered);
        };
        let op_bytes = local::slice_of(run.step.source, span)?;
        if let OpSpellingFilter::OneOf(allowed) = &branch.op_spellings {
            let mut op_ok = Flag::Lowered;
            for entry in allowed {
                if entry.as_ref() == op_bytes.0 {
                    op_ok = Flag::Raised;
                    break;
                }
            }
            if op_ok == Flag::Lowered {
                return Ok(Flag::Lowered);
            }
        }
        for entry in &branch.exclude_op_spellings {
            if entry.as_ref() == op_bytes.0 {
                return Ok(Flag::Lowered);
            }
        }
    }
    if !branch.source_one_of.is_empty()
        || !branch.exclude_source_one_of.is_empty()
        || !branch.matches.is_empty()
        || !branch.excludes.is_empty()
    {
        let src = local::slice_of(run.step.source, facts.span)?;
        for group in &branch.source_one_of {
            if local::word_list_matches(group, src.0) == Flag::Lowered {
                return Ok(Flag::Lowered);
            }
        }
        for item in &branch.exclude_source_one_of {
            if item.as_ref() == src.0 {
                return Ok(Flag::Lowered);
            }
        }
        for re in &branch.matches {
            if local::regex_is_match(re, src) == Flag::Lowered {
                return Ok(Flag::Lowered);
            }
        }
        for re in &branch.excludes {
            if local::regex_is_match(re, src) == Flag::Raised {
                return Ok(Flag::Lowered);
            }
        }
    }
    for test in &branch.fact_tests {
        let passed = if local::is_borrowed_text_fact(test.property) == Flag::Raised {
            session_svc
                .tree
                .with_fact_bytes(node, test.property, |bytes| {
                    local::check_fact_test_bytes(bytes, test)
                })?
                .unwrap_or(Flag::Lowered)
        } else {
            let val = session_svc.tree.fact(node, test.property)?;
            local::check_fact_test(&val, test)
        };
        if passed == Flag::Lowered {
            return Ok(Flag::Lowered);
        }
    }
    Ok(Flag::Raised)
}

/// Borrowed execution stage for `axes_child_through.rs`.
pub(super) struct AxesChildThroughStage<'m, S> {
    /// Borrowed matcher session service.
    pub(super) svc: &'m mut S,
}

impl<Owner, T, O> AxesChildThroughStage<'_, MatcherSessionService<'_, Owner, T, O>>
where
    Owner: MatcherServicePort,
    T: SyntaxTreeServicePort,
    O: MatcherObserver,
{
    /// Enqueue direct children of `item` along `field` onto `through_work` in reverse DFS order.
    fn push_through_field_children(
        &mut self,
        item: ChildNodeItem<T::Node>,
        field: WrapperField,
        anc: AncScope,
    ) {
        let start_len = self.svc.state.through_work.len();
        if anc == AncScope::Track {
            self.svc.state.through_work.push(ThroughWorkItem::LeaveAnc);
        }
        let after_leave = self.svc.state.through_work.len();
        match field {
            WrapperField::Field(field_code) => {
                match self.svc.tree.field_child(item.node, field_code) {
                    FieldChild::Absent => {
                        self.svc.state.truncate_through_work(start_len);
                    }
                    FieldChild::Single(child) => {
                        let child_facts = self.svc.tree.node(child);
                        self.svc.state.through_work.push(ThroughWorkItem::Visit {
                            node: child,
                            facts: child_facts,
                        });
                    }
                    FieldChild::Multiple => {
                        let node_base = self.svc.state.nodes_buf.len();
                        self.svc.tree.field_children(
                            item.node,
                            field_code,
                            &mut self.svc.state.nodes_buf,
                        );
                        for idx in (node_base..self.svc.state.nodes_buf.len()).rev() {
                            if let Some(&child) = self.svc.state.nodes_buf.get(idx) {
                                let child_facts = self.svc.tree.node(child);
                                self.svc.state.through_work.push(ThroughWorkItem::Visit {
                                    node: child,
                                    facts: child_facts,
                                });
                            }
                        }
                        self.svc.state.truncate_nodes_buf(node_base);
                        if self.svc.state.through_work.len() == after_leave {
                            self.svc.state.truncate_through_work(start_len);
                        }
                    }
                }
            }
            WrapperField::Any => {
                let node_base = self.svc.state.nodes_buf.len();
                self.svc
                    .tree
                    .children(item.node, &mut self.svc.state.nodes_buf);
                for idx in (node_base..self.svc.state.nodes_buf.len()).rev() {
                    if let Some(&child) = self.svc.state.nodes_buf.get(idx) {
                        let child_facts = self.svc.tree.node(child);
                        self.svc.state.through_work.push(ThroughWorkItem::Visit {
                            node: child,
                            facts: child_facts,
                        });
                    }
                }
                self.svc.state.truncate_nodes_buf(node_base);
                if self.svc.state.through_work.len() == after_leave {
                    self.svc.state.truncate_through_work(start_len);
                }
            }
        }
        if anc == AncScope::Track && self.svc.state.through_work.len() > after_leave {
            self.svc
                .state
                .through_work
                .push(ThroughWorkItem::EnterAnc(AncestorFrame {
                    node: item.node,
                    kind: item.facts.kind,
                }));
        }
    }

    /// Push matching `through` wrapper children of `item` onto `through_work`.
    fn enqueue_through_wrappers(
        &mut self,
        run: &VmRun<'_, '_, T::Node>,
        item: ChildNodeItem<T::Node>,
        ctx: ThroughCtx<'_>,
    ) -> Result<(), WalkError> {
        match ctx.through {
            CompiledChildThrough::Through(wrapper) if item.facts.kind == wrapper.kind => {
                self.push_through_field_children(item, WrapperField::Field(wrapper.field), ctx.anc);
            }
            CompiledChildThrough::Direct | CompiledChildThrough::Through(_) => {}
            CompiledChildThrough::ThroughAny(branches) => {
                for branch in branches.iter().rev() {
                    if branch.kind != item.facts.kind {
                        continue;
                    }
                    if wrapper_branch_matches(self.svc, run, item.node, item.facts, branch)?
                        == Flag::Lowered
                    {
                        continue;
                    }
                    self.push_through_field_children(item, branch.field, ctx.anc);
                }
            }
        }
        Ok(())
    }

    /// Yield `root_item` if its kind matches `ctx.kinds` and iteratively unwrap matching `through` wrappers.
    pub(super) fn eval_through(
        &mut self,
        axis: &mut AxisEval<'_, '_, '_, T::Node>,
        root_item: ChildNodeItem<T::Node>,
        ctx: ThroughCtx<'_>,
    ) -> Result<AxisStep, WalkError> {
        if matches!(ctx.through, CompiledChildThrough::Direct) {
            if local::kind_filter_matches(ctx.kinds, root_item.facts.kind) == Flag::Raised {
                return super::session::SessionStage { svc: self.svc }.step_cand(
                    axis,
                    Cand::Node {
                        node: root_item.node,
                        facts: root_item.facts,
                        fi: ctx.field_idx,
                    },
                );
            }
            return Ok(AxisStep::More);
        }
        let saved_anc = axis.run.step.extra_ancestors.len();
        let saved_counts_pos = self.svc.state.save_anc_counts();
        let work_base = self.svc.state.through_work.len();
        self.svc.state.through_work.push(ThroughWorkItem::Visit {
            node: root_item.node,
            facts: root_item.facts,
        });
        let mut outcome = Ok(AxisStep::More);
        while self.svc.state.through_work.len() > work_base
            && let Some(step_item) = self.svc.state.through_work.pop()
        {
            match step_item {
                ThroughWorkItem::EnterAnc(frame) => {
                    if ctx.anc == AncScope::Track {
                        axis.run.step.extra_ancestors.push(frame);
                        if let Err(err) = cache::anc_counts_add_kind(
                            &mut self.svc.state.anc_query_counts,
                            axis.run.anc_count_queries,
                            frame.kind,
                        ) {
                            outcome = Err(err);
                            break;
                        }
                    }
                }
                ThroughWorkItem::LeaveAnc => {
                    if ctx.anc == AncScope::Track
                        && let Some(popped) = axis.run.step.extra_ancestors.pop()
                        && let Err(err) = cache::anc_counts_sub_kind(
                            &mut self.svc.state.anc_query_counts,
                            axis.run.anc_count_queries,
                            popped.kind,
                        )
                    {
                        outcome = Err(err);
                        break;
                    }
                }
                ThroughWorkItem::Visit { node, facts } => {
                    let item = ChildNodeItem { node, facts };
                    if local::kind_filter_matches(ctx.kinds, item.facts.kind) == Flag::Raised {
                        match (super::session::SessionStage { svc: self.svc }).step_cand(
                            axis,
                            Cand::Node {
                                node: item.node,
                                facts: item.facts,
                                fi: ctx.field_idx,
                            },
                        ) {
                            Ok(AxisStep::More) => {}
                            other => {
                                outcome = other;
                                break;
                            }
                        }
                    }
                    if let Err(err) = self.enqueue_through_wrappers(axis.run, item, ctx) {
                        outcome = Err(err);
                        break;
                    }
                }
            }
        }
        self.svc.state.truncate_through_work(work_base);
        if ctx.anc == AncScope::Track {
            axis.run.step.extra_ancestors.truncate(saved_anc);
        }
        let restore_res = self.svc.state.restore_anc_counts(saved_counts_pos);
        let step = outcome?;
        restore_res?;
        Ok(step)
    }
}
