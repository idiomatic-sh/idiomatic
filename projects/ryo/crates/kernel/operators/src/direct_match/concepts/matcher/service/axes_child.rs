//! General child/field/token/`through` axis navigation (`exec_child_axis`).

use super::super::interface::MatcherServicePort;
use super::super::schema::{AncDelta, AxisStep, ChildMatch, MatchFlow};
use super::super::types::{AxisEval, CachedDirectItem, Cand};
use super::{ChildNodeItem, MatcherSessionService, ThroughCtx, anc_counts, local};
use crate::direct_match::concepts::vm_ir::schema::{AncScope, AxisExec, FieldScope, SibPosFilter};
use crate::direct_match::concepts::vm_ops::schema::{
    ChildAxisData, CompiledChildThrough, DirectItemsGranularity, VmOp,
};
use crate::direct_walk::schema::AncestorFrame;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_tree::interface::SyntaxTreeServicePort;
use ryo_language::walk::concepts::syntax_tree::schema::{FieldChild, TokenSelection};
use ryo_language::{Count, FieldCode, Flag, KindBits};
use ryo_plan::pattern_plan::types::MatchElement;

/// Test whether `actual` satisfies an optional field restriction `scope`.
#[inline]
const fn field_allows(scope: FieldScope, actual: FieldCode) -> Flag {
    match scope {
        FieldScope::Any => Flag::Raised,
        FieldScope::Field(want) => {
            if actual.0 == want.0 {
                Flag::Raised
            } else {
                Flag::Lowered
            }
        }
    }
}

/// Return `Flag::Raised` when a child of kind `child_kind` can match `spec.kinds` or `spec.through`.
#[inline]
fn child_kind_may_match(spec: &ChildAxisData, child_kind: KindBits) -> Flag {
    if local::kind_filter_matches(&spec.kinds, child_kind) == Flag::Raised {
        return Flag::Raised;
    }
    match &spec.through {
        CompiledChildThrough::Direct => Flag::Lowered,
        CompiledChildThrough::Through(wrapper) => {
            if child_kind == wrapper.kind {
                Flag::Raised
            } else {
                Flag::Lowered
            }
        }
        CompiledChildThrough::ThroughAny(branches) => {
            for branch in branches {
                if branch.kind == child_kind {
                    return Flag::Raised;
                }
            }
            Flag::Lowered
        }
    }
}

/// Select the child operation once, before enumerating the owner's children.
fn child_match<'a>(spec: &ChildAxisData, body: &'a [VmOp]) -> ChildMatch<'a> {
    if !matches!(spec.through, CompiledChildThrough::Direct)
        || !matches!(
            spec.exec,
            AxisExec::ProbeAbsent
                | AxisExec::ProbeExists
                | AxisExec::ProbeCount(_)
                | AxisExec::ProbeMoreThan(_)
        )
    {
        return ChildMatch::Bind;
    }
    if let [VmOp::EndSub] = body {
        return ChildMatch::Kind;
    }
    if let [VmOp::CheckFact { reg, test }, VmOp::EndSub] = body
        && *reg == spec.dst
        && local::borrows_fact(test) == Flag::Raised
    {
        return ChildMatch::Fact(test);
    }
    ChildMatch::Bind
}

impl<Owner, T> MatcherSessionService<'_, Owner, T>
where
    Owner: MatcherServicePort,
    T: SyntaxTreeServicePort,
{
    /// Traverse mixed direct child AST nodes and tokens (`MatchElement::Element`).
    fn exec_child_elements(
        &mut self,
        axis: &mut AxisEval<'_, '_, '_, T::Node>,
        owner_frame: AncestorFrame<T::Node>,
        spec: &ChildAxisData,
    ) -> Result<AxisStep, WalkError> {
        let sidx = self.ensure_direct_items_exact(
            axis.run.step,
            owner_frame.node,
            DirectItemsGranularity::AllTokens,
        );
        let base = Count(self.state.sib_scratch.len());
        if let Some(slot) = self.state.direct_items.slots.get(sidx.0) {
            self.state.sib_scratch.extend_from_slice(&slot.active.items);
        }
        let end = self.state.sib_scratch.len();
        let mut field_pos = 0_usize;
        let mut step_out = AxisStep::More;
        for idx in base.0..end {
            let Some(&item) = self.state.sib_scratch.get(idx) else {
                break;
            };
            match item {
                CachedDirectItem::Node { node, facts, .. }
                    if field_allows(spec.field, facts.field) == Flag::Raised =>
                {
                    let ctx = ThroughCtx {
                        kinds: &spec.kinds,
                        through: &spec.through,
                        anc: spec.anc,
                        field_idx: Count(field_pos),
                    };
                    field_pos += 1;
                    let res = self.eval_through(axis, ChildNodeItem { node, facts }, ctx)?;
                    if res != AxisStep::More {
                        step_out = res;
                        break;
                    }
                }
                CachedDirectItem::Token {
                    token, idx: pos, ..
                } if field_allows(spec.field, token.field) == Flag::Raised => {
                    let field_idx = Count(field_pos);
                    field_pos += 1;
                    if local::kind_filter_matches(&spec.kinds, token.kind) == Flag::Raised {
                        let res = self.step_cand(
                            axis,
                            Cand::Token {
                                owner: owner_frame,
                                token,
                                fi: field_idx,
                                pos,
                            },
                        )?;
                        if res != AxisStep::More {
                            step_out = res;
                            break;
                        }
                    }
                }
                CachedDirectItem::Node { .. } | CachedDirectItem::Token { .. } => {}
            }
        }
        self.state.truncate_sib_scratch(base);
        Ok(step_out)
    }

    /// Traverse direct child AST nodes (`MatchElement::Node`).
    fn exec_child_nodes(
        &mut self,
        axis: &mut AxisEval<'_, '_, '_, T::Node>,
        owner_node: T::Node,
        spec: &ChildAxisData,
    ) -> Result<AxisStep, WalkError> {
        let node_base = Count(self.state.nodes_buf.0.len());
        if spec.pos_filter == SibPosFilter::Any
            && let FieldScope::Field(field) = spec.field
        {
            match self.tree.field_child(owner_node, field) {
                FieldChild::Absent => return Ok(AxisStep::More),
                FieldChild::Single(child) => self.state.nodes_buf.0.push(child),
                FieldChild::Multiple => {
                    self.tree
                        .field_children(owner_node, field, &mut self.state.nodes_buf);
                }
            }
        } else {
            self.tree.children(owner_node, &mut self.state.nodes_buf);
        }
        let needs_field =
            spec.pos_filter != SibPosFilter::Any && matches!(spec.field, FieldScope::Field(_));
        let body = axis
            .run
            .prog
            .ops
            .get(axis.sess.sub_pc.0..axis.sess.cont_pc.0)
            .ok_or(WalkError::Library)?;
        let operation = child_match(spec, body);
        let len = self.state.nodes_buf.0.len() - node_base.0;
        let mut field_pos = 0_usize;
        let mut res = AxisStep::More;
        for offset in 0..len {
            let Some(&child) = self.state.nodes_buf.0.get(node_base.0 + offset) else {
                break;
            };
            let known = needs_field.then(|| self.tree.node(child));
            if let Some(facts) = known
                && field_allows(spec.field, facts.field) == Flag::Lowered
            {
                continue;
            }
            let field_idx = Count(field_pos);
            field_pos += 1;
            if (offset == 0
                && matches!(
                    spec.pos_filter,
                    SibPosFilter::NeedsPrev | SibPosFilter::NeedsBoth
                ))
                || (offset + 1 == len
                    && matches!(
                        spec.pos_filter,
                        SibPosFilter::NeedsNext | SibPosFilter::NeedsBoth
                    ))
            {
                continue;
            }
            let kind = known.map_or_else(|| self.tree.node_kind(child), |facts| facts.kind);
            if child_kind_may_match(spec, kind) == Flag::Lowered {
                continue;
            }
            res = match operation {
                ChildMatch::Bind => {
                    let item = ChildNodeItem {
                        node: child,
                        facts: known.unwrap_or_else(|| self.tree.node(child)),
                    };
                    let ctx = ThroughCtx {
                        kinds: &spec.kinds,
                        through: &spec.through,
                        anc: spec.anc,
                        field_idx,
                    };
                    self.eval_through(axis, item, ctx)?
                }
                ChildMatch::Kind | ChildMatch::Fact(_) => {
                    if let ChildMatch::Fact(test) = operation
                        && self.test_borrowed(child, test)? == Flag::Lowered
                    {
                        continue;
                    }
                    if self.verify_active_key_filter(axis.run, self.state.cont_depth)?
                        == Flag::Lowered
                    {
                        continue;
                    }
                    axis.sess.record_probe_hit()
                }
            };
            if res != AxisStep::More {
                break;
            }
        }
        self.state.truncate_nodes_buf(node_base);
        Ok(res)
    }

    /// Traverse direct child lexical tokens (`MatchElement::Token`).
    fn exec_child_tokens(
        &mut self,
        axis: &mut AxisEval<'_, '_, '_, T::Node>,
        owner_frame: AncestorFrame<T::Node>,
        spec: &ChildAxisData,
    ) -> Result<AxisStep, WalkError> {
        let selection = TokenSelection::from(&spec.tok_scope);
        let tok_base = self.load_toks(axis.run.step, owner_frame.node, selection);
        let tok_end = self.state.toks_buf.0.len();
        let mut field_pos = 0_usize;
        let mut res = AxisStep::More;
        for idx in tok_base.0..tok_end {
            let Some(&tok) = self.state.toks_buf.0.get(idx) else {
                break;
            };
            if field_allows(spec.field, tok.field) == Flag::Lowered {
                continue;
            }
            let field_idx = Count(field_pos);
            field_pos += 1;
            if local::kind_filter_matches(&spec.kinds, tok.kind) == Flag::Lowered {
                continue;
            }
            res = self.step_cand(
                axis,
                Cand::Token {
                    owner: owner_frame,
                    token: tok,
                    fi: field_idx,
                    pos: Count(idx - tok_base.0),
                },
            )?;
            if res != AxisStep::More {
                break;
            }
        }
        self.state.truncate_toks_buf(tok_base);
        Ok(res)
    }

    /// Execute a general child, field, token, or `through` axis step.
    pub(super) fn exec_child_axis(
        &mut self,
        axis: &mut AxisEval<'_, '_, '_, T::Node>,
        owner: Cand<T::Node>,
        spec: &ChildAxisData,
    ) -> Result<MatchFlow, WalkError> {
        let Cand::Node {
            node: owner_node,
            facts: owner_facts,
            ..
        } = owner
        else {
            return self.finish_axis(axis, AxisStep::More);
        };
        let owner_frame = AncestorFrame {
            node: owner_node,
            kind: owner_facts.kind,
        };
        if spec.anc == AncScope::Track {
            axis.sess.anc_delta = AncDelta::Pushed {
                saved_extra_len: Count(axis.run.step.extra_ancestors.len()),
            };
            axis.run.step.extra_ancestors.push(owner_frame);
            anc_counts::anc_counts_add_kind(
                &mut self.state.anc_query_counts,
                axis.run.anc_count_queries,
                owner_frame.kind,
            )?;
        }
        let step_res = match spec.element {
            MatchElement::Element => self.exec_child_elements(axis, owner_frame, spec),
            MatchElement::Node => self.exec_child_nodes(axis, owner_node, spec),
            MatchElement::Token => self.exec_child_tokens(axis, owner_frame, spec),
            MatchElement::File | MatchElement::Line => Ok(AxisStep::More),
        };
        if spec.anc == AncScope::Track {
            axis.run
                .step
                .extra_ancestors
                .truncate(axis.run.step.extra_ancestors.len().saturating_sub(1));
            let sub_res = anc_counts::anc_counts_sub_kind(
                &mut self.state.anc_query_counts,
                axis.run.anc_count_queries,
                owner_frame.kind,
            );
            let step = step_res?;
            sub_res?;
            return self.finish_axis(axis, step);
        }
        self.finish_axis(axis, step_res?)
    }
}
