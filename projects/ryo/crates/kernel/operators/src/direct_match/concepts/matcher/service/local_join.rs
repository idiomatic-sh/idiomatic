//! Pushed join-test evaluation comparing a register candidate against an already-bound slot.

use super::super::interface::MatcherServicePort;
use super::super::schema::{
    FloatKeyText, JoinCompareOutcome, JoinVal, JoinValFound, KeyNum, RootNode,
};
use super::super::types::{Cand, NodeStep, VmRun};
use super::{MatcherSessionService, local};
use crate::direct_match::concepts::program_ir::schema::{BorrowedTextFact, DirectBoundNode};
use crate::direct_match::concepts::vm_ir::schema::{
    CompiledJoinTest, JoinAffix, JoinTarget, SourceBytes,
};
use crate::direct_match::schema::BoundSlot;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_stream::schema::{FloatPrecision, SyntaxValue};
use ryo_language::walk::concepts::syntax_tree::interface::SyntaxTreeServicePort;
use ryo_language::walk::concepts::syntax_tree::schema::{NodeOperator, SyntaxFactBytesView};
use ryo_language::{ByteSpan, Count, Flag, NameText, SyntaxProperty};
use ryo_plan::pattern_plan::types::MatchProperty;

/// Convert a materialized `SyntaxValue` into a comparable `JoinValFound`.
pub(super) fn from_join_fact(val: SyntaxValue) -> JoinValFound<'static> {
    match val {
        SyntaxValue::Number(num) => JoinValFound::Found(JoinVal::Num(KeyNum(i64::from(num)))),
        SyntaxValue::Text(text) => JoinValFound::Found(JoinVal::Compact(text)),
        SyntaxValue::BindingState(state) => JoinValFound::Found(JoinVal::Bytes(SourceBytes(
            NameText::from(state).0.as_bytes(),
        ))),
        SyntaxValue::BindingAccess(access) => JoinValFound::Found(JoinVal::Bytes(SourceBytes(
            NameText::from(access).0.as_bytes(),
        ))),
        SyntaxValue::PatternStatus(status) => JoinValFound::Found(JoinVal::Bytes(SourceBytes(
            NameText::from(status).0.as_bytes(),
        ))),
        SyntaxValue::FloatOrder { key, precision } => JoinValFound::Found(JoinVal::Float {
            key: FloatKeyText(key),
            precision,
        }),
        SyntaxValue::Expression(expr_key) => JoinValFound::Found(JoinVal::Expr(expr_key)),
        SyntaxValue::Absent | SyntaxValue::Items(_) => JoinValFound::Absent,
    }
}

/// Assign total-order type rank across distinct `JoinVal` variants.
#[inline]
const fn join_val_rank(val: &JoinVal<'_>) -> Count {
    match val {
        JoinVal::Num(_) => Count(0),
        JoinVal::Bytes(_) | JoinVal::Compact(_) => Count(1),
        JoinVal::Float { .. } => Count(2),
        JoinVal::Expr(_) => Count(3),
    }
}

/// Compare two resolved `JoinVal`s applying numeric/affix transforms from `join_test`.
pub(super) fn compare_join_vals(
    lhs: &JoinVal<'_>,
    rhs: &JoinVal<'_>,
    join_test: &CompiledJoinTest,
) -> JoinCompareOutcome {
    let ord = match (lhs, rhs) {
        (JoinVal::Num(lhs_num), JoinVal::Num(rhs_num)) => {
            let lhs_val = match join_test.self_affix {
                JoinAffix::Add(delta) => match lhs_num.0.checked_add(delta) {
                    Some(sum) => sum,
                    None => return JoinCompareOutcome::Undefined,
                },
                JoinAffix::None | JoinAffix::StripPrefix(_) | JoinAffix::StripSuffix(_) => {
                    lhs_num.0
                }
            };
            let rhs_val = match join_test.other_affix {
                JoinAffix::Add(delta) => match rhs_num.0.checked_add(delta) {
                    Some(sum) => sum,
                    None => return JoinCompareOutcome::Undefined,
                },
                JoinAffix::None | JoinAffix::StripPrefix(_) | JoinAffix::StripSuffix(_) => {
                    rhs_num.0
                }
            };
            lhs_val.cmp(&rhs_val)
        }
        (JoinVal::Bytes(lhs_bytes), JoinVal::Bytes(rhs_bytes)) => {
            local::apply_join_affix(&join_test.self_affix, *lhs_bytes)
                .0
                .cmp(local::apply_join_affix(&join_test.other_affix, *rhs_bytes).0)
        }
        (JoinVal::Compact(lhs_text), JoinVal::Compact(rhs_text)) => {
            local::apply_join_affix(&join_test.self_affix, SourceBytes(lhs_text.as_bytes()))
                .0
                .cmp(
                    local::apply_join_affix(
                        &join_test.other_affix,
                        SourceBytes(rhs_text.as_bytes()),
                    )
                    .0,
                )
        }
        (JoinVal::Bytes(lhs_bytes), JoinVal::Compact(rhs_text)) => {
            local::apply_join_affix(&join_test.self_affix, *lhs_bytes)
                .0
                .cmp(
                    local::apply_join_affix(
                        &join_test.other_affix,
                        SourceBytes(rhs_text.as_bytes()),
                    )
                    .0,
                )
        }
        (JoinVal::Compact(lhs_text), JoinVal::Bytes(rhs_bytes)) => {
            local::apply_join_affix(&join_test.self_affix, SourceBytes(lhs_text.as_bytes()))
                .0
                .cmp(local::apply_join_affix(&join_test.other_affix, *rhs_bytes).0)
        }
        (
            JoinVal::Float {
                precision: FloatPrecision::Inferred(inferred),
                ..
            },
            JoinVal::Float {
                key: rhs_key,
                precision: FloatPrecision::Single,
            },
        ) => inferred.as_str().cmp(rhs_key.0.as_str()),
        (
            JoinVal::Float {
                key: lhs_key,
                precision: FloatPrecision::Single,
            },
            JoinVal::Float {
                precision: FloatPrecision::Inferred(inferred),
                ..
            },
        ) => lhs_key.0.as_str().cmp(inferred.as_str()),
        (JoinVal::Float { key: lhs_key, .. }, JoinVal::Float { key: rhs_key, .. }) => {
            lhs_key.cmp(rhs_key)
        }
        (JoinVal::Expr(lhs_expr), JoinVal::Expr(rhs_expr)) => {
            local::compare_expr_keys(lhs_expr, rhs_expr)
        }
        (
            JoinVal::Num(_)
            | JoinVal::Bytes(_)
            | JoinVal::Compact(_)
            | JoinVal::Float { .. }
            | JoinVal::Expr(_),
            JoinVal::Num(_)
            | JoinVal::Bytes(_)
            | JoinVal::Compact(_)
            | JoinVal::Float { .. }
            | JoinVal::Expr(_),
        ) => join_val_rank(lhs).cmp(&join_val_rank(rhs)),
    };
    JoinCompareOutcome::Ordered(ord)
}

impl<Node> NodeStep<'_, Node> {
    /// Compute 1-based line, end-line, or column scalar join values for `span`.
    pub(super) fn span_line_col(
        &mut self,
        span: ByteSpan,
        prop: MatchProperty,
    ) -> JoinValFound<'static> {
        let pos = if prop == MatchProperty::EndLine {
            span.end.0.saturating_sub(1).max(span.start.0)
        } else {
            span.start.0
        };
        let Ok(off) = usize::try_from(pos) else {
            return JoinValFound::Absent;
        };
        if off > self.source.0.len() {
            return JoinValFound::Absent;
        }
        let starts = local::ensure_line_starts(self.source, self.line_starts);
        let line = starts.partition_point(|start| start.0 <= off);
        let val = if prop == MatchProperty::Column {
            let Some(base) = line.checked_sub(1).and_then(|idx| starts.get(idx)) else {
                return JoinValFound::Absent;
            };
            off - base.0 + 1
        } else {
            line
        };
        match i64::try_from(val) {
            Ok(num) => JoinValFound::Found(JoinVal::Num(KeyNum(num))),
            Err(_) => JoinValFound::Absent,
        }
    }
}

impl<Owner, T> MatcherSessionService<'_, Owner, T>
where
    Owner: MatcherServicePort,
    T: SyntaxTreeServicePort,
{
    /// Read a join comparison value from an already-bound capture slot.
    fn read_bound_join_val<'a>(
        &self,
        step: &mut NodeStep<'a, T::Node>,
        slot: BoundSlot<T::Node>,
        prop: MatchProperty,
    ) -> Result<JoinValFound<'a>, WalkError> {
        Ok(match prop {
            MatchProperty::Start => {
                JoinValFound::Found(JoinVal::Num(KeyNum(i64::from(slot.start.0))))
            }
            MatchProperty::End => JoinValFound::Found(JoinVal::Num(KeyNum(i64::from(slot.end.0)))),
            MatchProperty::FieldIndex => match i64::try_from(slot.field_index.0) {
                Ok(num) => JoinValFound::Found(JoinVal::Num(KeyNum(num))),
                Err(_) => JoinValFound::Absent,
            },
            MatchProperty::Line | MatchProperty::EndLine | MatchProperty::Column => step
                .span_line_col(
                    ByteSpan {
                        start: slot.start,
                        end: slot.end,
                    },
                    prop,
                ),
            MatchProperty::Text => JoinValFound::Found(JoinVal::Bytes(local::slice_of(
                step.source,
                ByteSpan {
                    start: slot.start,
                    end: slot.end,
                },
            )?)),
            MatchProperty::Op => {
                let DirectBoundNode::Node(node) = slot.node else {
                    return Ok(JoinValFound::Absent);
                };
                let NodeOperator::Present { span: op_span, .. } = self.tree.operator(node) else {
                    return Ok(JoinValFound::Absent);
                };
                JoinValFound::Found(JoinVal::Bytes(local::slice_of(step.source, op_span)?))
            }
            MatchProperty::Fact(fact_prop) => {
                from_join_fact(self.read_bound_fact(slot.node, fact_prop)?)
            }
            MatchProperty::File
            | MatchProperty::FileLines
            | MatchProperty::FileExecutable
            | MatchProperty::FileModule
            | MatchProperty::FileReadable => JoinValFound::Absent,
        })
    }

    /// Read a join comparison value from a live VM register candidate.
    fn read_cand_join_val<'a>(
        &self,
        step: &mut NodeStep<'a, T::Node>,
        cand: Cand<T::Node>,
        prop: MatchProperty,
    ) -> Result<JoinValFound<'a>, WalkError> {
        let (span, field_idx) = match cand {
            Cand::Node { facts, fi, .. } => (facts.span, fi),
            Cand::Token { token, fi, .. } => (token.span, fi),
        };
        Ok(match prop {
            MatchProperty::Start => {
                JoinValFound::Found(JoinVal::Num(KeyNum(i64::from(span.start.0))))
            }
            MatchProperty::End => JoinValFound::Found(JoinVal::Num(KeyNum(i64::from(span.end.0)))),
            MatchProperty::FieldIndex => match i64::try_from(field_idx.0) {
                Ok(num) => JoinValFound::Found(JoinVal::Num(KeyNum(num))),
                Err(_) => JoinValFound::Absent,
            },
            MatchProperty::Line | MatchProperty::EndLine | MatchProperty::Column => {
                step.span_line_col(span, prop)
            }
            MatchProperty::Text => {
                JoinValFound::Found(JoinVal::Bytes(local::slice_of(step.source, span)?))
            }
            MatchProperty::Op => {
                let Cand::Node { node, .. } = cand else {
                    return Ok(JoinValFound::Absent);
                };
                let NodeOperator::Present { span: op_span, .. } = self.tree.operator(node) else {
                    return Ok(JoinValFound::Absent);
                };
                JoinValFound::Found(JoinVal::Bytes(local::slice_of(step.source, op_span)?))
            }
            MatchProperty::Fact(fact_prop) => from_join_fact(self.read_fact(cand, fact_prop)?),
            MatchProperty::File
            | MatchProperty::FileLines
            | MatchProperty::FileExecutable
            | MatchProperty::FileModule
            | MatchProperty::FileReadable => JoinValFound::Absent,
        })
    }

    /// Resolve the AST node handle of `other`.
    #[inline]
    fn resolve_other_node(&self, cand: Cand<T::Node>, other: JoinTarget) -> RootNode<T::Node> {
        match other {
            JoinTarget::SelfCand => match cand {
                Cand::Node { node, .. } => RootNode::Bound(node),
                Cand::Token { .. } => RootNode::Unset,
            },
            JoinTarget::Slot(other_slot) => self.state.join_node(other_slot),
        }
    }

    /// Evaluate a zero-alloc borrowed-fact vs borrowed-fact join directly via `fact_bytes`.
    fn check_borrowed_fact_pair(
        &self,
        lhs_node: T::Node,
        lhs_prop: SyntaxProperty,
        rhs_node: T::Node,
        rhs_prop: SyntaxProperty,
        join_test: &CompiledJoinTest,
    ) -> Result<Flag, WalkError> {
        let lhs_fact = self.tree.fact_bytes(lhs_node, lhs_prop)?;
        let SyntaxFactBytesView::Bytes(lhs_raw) = SyntaxFactBytesView::from(&lhs_fact) else {
            return Ok(Flag::Lowered);
        };
        let rhs_fact = self.tree.fact_bytes(rhs_node, rhs_prop)?;
        let SyntaxFactBytesView::Bytes(rhs_raw) = SyntaxFactBytesView::from(&rhs_fact) else {
            return Ok(Flag::Lowered);
        };
        let lhs_slice = local::apply_join_affix(&join_test.self_affix, SourceBytes(lhs_raw.into()));
        let rhs_slice =
            local::apply_join_affix(&join_test.other_affix, SourceBytes(rhs_raw.into()));
        Ok(local::apply_ord(
            join_test.operator,
            lhs_slice.0.cmp(rhs_slice.0),
        ))
    }

    /// Evaluate a zero-alloc borrowed-fact vs source-text join directly via `fact_bytes`.
    fn check_borrowed_fact_vs_text(
        &self,
        run: &VmRun<'_, '_, T::Node>,
        cand: Cand<T::Node>,
        lhs_node: T::Node,
        lhs_prop: SyntaxProperty,
        join_test: &CompiledJoinTest,
    ) -> Result<Flag, WalkError> {
        let rhs_span = match join_test.other {
            JoinTarget::SelfCand => cand.span(),
            JoinTarget::Slot(other_slot) => {
                let Some(other) = self
                    .state
                    .slots
                    .as_slice()
                    .iter()
                    .find(|bound| bound.slot == other_slot)
                    .copied()
                else {
                    return Ok(Flag::Lowered);
                };
                ByteSpan {
                    start: other.start,
                    end: other.end,
                }
            }
        };
        let rhs_bytes = local::apply_join_affix(
            &join_test.other_affix,
            local::slice_of(run.step.source, rhs_span)?,
        );
        let lhs_fact = self.tree.fact_bytes(lhs_node, lhs_prop)?;
        Ok(match SyntaxFactBytesView::from(&lhs_fact) {
            SyntaxFactBytesView::Bytes(lhs_raw) => {
                let lhs_slice =
                    local::apply_join_affix(&join_test.self_affix, SourceBytes(lhs_raw.into()));
                local::apply_ord(join_test.operator, lhs_slice.0.cmp(rhs_bytes.0))
            }
            SyntaxFactBytesView::Absent => Flag::Lowered,
        })
    }

    /// Evaluate a zero-alloc source-text vs borrowed-fact join directly via `fact_bytes`.
    fn check_text_vs_borrowed_fact(
        &self,
        run: &VmRun<'_, '_, T::Node>,
        cand: Cand<T::Node>,
        rhs_node: T::Node,
        rhs_prop: SyntaxProperty,
        join_test: &CompiledJoinTest,
    ) -> Result<Flag, WalkError> {
        let lhs_bytes = local::apply_join_affix(
            &join_test.self_affix,
            local::slice_of(run.step.source, cand.span())?,
        );
        let rhs_fact = self.tree.fact_bytes(rhs_node, rhs_prop)?;
        Ok(match SyntaxFactBytesView::from(&rhs_fact) {
            SyntaxFactBytesView::Bytes(rhs_raw) => {
                let rhs_slice =
                    local::apply_join_affix(&join_test.other_affix, SourceBytes(rhs_raw.into()));
                local::apply_ord(join_test.operator, lhs_bytes.0.cmp(rhs_slice.0))
            }
            SyntaxFactBytesView::Absent => Flag::Lowered,
        })
    }

    /// Evaluate a pushed two-slot join predicate comparing `cand` against `join_test.other`.
    pub(super) fn check_join(
        &self,
        run: &mut VmRun<'_, '_, T::Node>,
        cand: Cand<T::Node>,
        join_test: &CompiledJoinTest,
    ) -> Result<Flag, WalkError> {
        if let (
            Cand::Node { node: lhs_node, .. },
            MatchProperty::Fact(lhs_prop),
            MatchProperty::Fact(rhs_prop),
        ) = (cand, join_test.self_prop, join_test.other_prop)
            && BorrowedTextFact::from(lhs_prop).0 == Flag::Raised
            && BorrowedTextFact::from(rhs_prop).0 == Flag::Raised
        {
            let RootNode::Bound(rhs_node) = self.resolve_other_node(cand, join_test.other) else {
                return Ok(Flag::Lowered);
            };
            return self
                .check_borrowed_fact_pair(lhs_node, lhs_prop, rhs_node, rhs_prop, join_test);
        }
        if let (
            Cand::Node { node: lhs_node, .. },
            MatchProperty::Fact(lhs_prop),
            MatchProperty::Text,
        ) = (cand, join_test.self_prop, join_test.other_prop)
            && BorrowedTextFact::from(lhs_prop).0 == Flag::Raised
        {
            return self.check_borrowed_fact_vs_text(run, cand, lhs_node, lhs_prop, join_test);
        }
        if let (MatchProperty::Text, MatchProperty::Fact(rhs_prop)) =
            (join_test.self_prop, join_test.other_prop)
            && BorrowedTextFact::from(rhs_prop).0 == Flag::Raised
        {
            let RootNode::Bound(rhs_node) = self.resolve_other_node(cand, join_test.other) else {
                return Ok(Flag::Lowered);
            };
            return self.check_text_vs_borrowed_fact(run, cand, rhs_node, rhs_prop, join_test);
        }
        let rhs_found = match join_test.other {
            JoinTarget::SelfCand => {
                self.read_cand_join_val(run.step, cand, join_test.other_prop)?
            }
            JoinTarget::Slot(other_slot) => {
                let Some(other) = self
                    .state
                    .slots
                    .as_slice()
                    .iter()
                    .find(|bound| bound.slot == other_slot)
                    .copied()
                else {
                    return Ok(Flag::Lowered);
                };
                self.read_bound_join_val(run.step, other, join_test.other_prop)?
            }
        };
        let lhs_found = self.read_cand_join_val(run.step, cand, join_test.self_prop)?;
        let (JoinValFound::Found(lhs), JoinValFound::Found(rhs)) = (lhs_found, rhs_found) else {
            return Ok(Flag::Lowered);
        };
        match compare_join_vals(&lhs, &rhs, join_test) {
            JoinCompareOutcome::Undefined => Ok(Flag::Lowered),
            JoinCompareOutcome::Ordered(ord) => Ok(local::apply_ord(join_test.operator, ord)),
        }
    }
}
