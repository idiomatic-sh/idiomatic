//! Pushed join-test evaluation comparing a register candidate against an already-bound slot.

use super::MatcherSessionService;
use super::local;
use super::super::interface::MatcherServicePort;
use super::super::types::{Cand, FloatKeyText, JoinVal, JoinValFound, KeyNum, VmRun};
use crate::direct_match::concepts::vm_ir::schema::{CompiledJoinTest, JoinAffix, JoinTarget};
use crate::direct_match::schema::{BoundSlot, DirectBoundNode, SourceBytes};
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_stream::schema::{FloatPrecision, SyntaxValue};
use ryo_language::walk::concepts::syntax_tree::interface::SyntaxTreeServicePort;
use ryo_language::walk::concepts::syntax_tree::schema::NodeOperator;
use ryo_language::{ByteSpan, Count, Flag, NameText};
use ryo_plan::pattern_plan::types::MatchProperty;
use std::cmp::Ordering;

fn from_join_fact(val: SyntaxValue) -> JoinValFound<'static> {
    match val {
        SyntaxValue::Number(n) => JoinValFound::Found(JoinVal::Num(KeyNum(i64::from(n)))),
        SyntaxValue::Text(t) => JoinValFound::Found(JoinVal::Compact(t)),
        SyntaxValue::BindingState(v) => {
            JoinValFound::Found(JoinVal::Bytes(SourceBytes(NameText::from(v).0.as_bytes())))
        }
        SyntaxValue::BindingAccess(v) => {
            JoinValFound::Found(JoinVal::Bytes(SourceBytes(NameText::from(v).0.as_bytes())))
        }
        SyntaxValue::PatternStatus(v) => {
            JoinValFound::Found(JoinVal::Bytes(SourceBytes(NameText::from(v).0.as_bytes())))
        }
        SyntaxValue::FloatOrder { key, precision } => JoinValFound::Found(JoinVal::Float {
            key: FloatKeyText(key),
            precision,
        }),
        SyntaxValue::Expression(ek) => JoinValFound::Found(JoinVal::Expr(ek)),
        _ => JoinValFound::Absent,
    }
}

fn span_line_col(
    source: SourceBytes<'_>,
    line_starts: &mut Vec<Count>,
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
    if off > source.0.len() {
        return JoinValFound::Absent;
    }
    let ls = local::ensure_line_starts(source, line_starts);
    let line = ls.partition_point(|st| st.0 <= off);
    let val = if prop == MatchProperty::Column {
        let Some(base) = line.checked_sub(1).and_then(|idx| ls.get(idx)) else {
            return JoinValFound::Absent;
        };
        off - base.0 + 1
    } else {
        line
    };
    match i64::try_from(val) {
        Ok(n) => JoinValFound::Found(JoinVal::Num(KeyNum(n))),
        Err(_) => JoinValFound::Absent,
    }
}

impl<Owner: MatcherServicePort, T: SyntaxTreeServicePort> MatcherSessionService<'_, Owner, T> {
    fn read_bound_join_val<'a>(
        &self,
        source: SourceBytes<'a>,
        line_starts: &mut Vec<Count>,
        slot: BoundSlot<T::Node>,
        prop: MatchProperty,
    ) -> Result<JoinValFound<'a>, WalkError> {
        Ok(match prop {
            MatchProperty::Start => {
                JoinValFound::Found(JoinVal::Num(KeyNum(i64::from(slot.start.0))))
            }
            MatchProperty::End => {
                JoinValFound::Found(JoinVal::Num(KeyNum(i64::from(slot.end.0))))
            }
            MatchProperty::FieldIndex => match i64::try_from(slot.field_index.0) {
                Ok(n) => JoinValFound::Found(JoinVal::Num(KeyNum(n))),
                Err(_) => JoinValFound::Absent,
            },
            MatchProperty::Line | MatchProperty::EndLine | MatchProperty::Column => span_line_col(
                source,
                line_starts,
                ByteSpan {
                    start: slot.start,
                    end: slot.end,
                },
                prop,
            ),
            MatchProperty::Text => JoinValFound::Found(JoinVal::Bytes(local::slice_of(
                source,
                ByteSpan {
                    start: slot.start,
                    end: slot.end,
                },
            )?)),
            MatchProperty::Op => {
                let DirectBoundNode::Node(node) = slot.node else {
                    return Ok(JoinValFound::Absent);
                };
                let NodeOperator::Present { span: osp, .. } = self.tree.operator(node) else {
                    return Ok(JoinValFound::Absent);
                };
                JoinValFound::Found(JoinVal::Bytes(local::slice_of(source, osp)?))
            }
            MatchProperty::Fact(fp) => from_join_fact(self.read_bound_fact(slot.node, fp)?),
            _ => JoinValFound::Absent,
        })
    }

    fn read_cand_join_val<'a>(
        &self,
        source: SourceBytes<'a>,
        line_starts: &mut Vec<Count>,
        cand: Cand<T::Node>,
        prop: MatchProperty,
    ) -> Result<JoinValFound<'a>, WalkError> {
        let (sp, fi) = match cand {
            Cand::Node { facts, fi, .. } => (facts.span, fi),
            Cand::Token { token, fi, .. } => (token.span, fi),
        };
        Ok(match prop {
            MatchProperty::Start => {
                JoinValFound::Found(JoinVal::Num(KeyNum(i64::from(sp.start.0))))
            }
            MatchProperty::End => JoinValFound::Found(JoinVal::Num(KeyNum(i64::from(sp.end.0)))),
            MatchProperty::FieldIndex => match i64::try_from(fi.0) {
                Ok(n) => JoinValFound::Found(JoinVal::Num(KeyNum(n))),
                Err(_) => JoinValFound::Absent,
            },
            MatchProperty::Line | MatchProperty::EndLine | MatchProperty::Column => {
                span_line_col(source, line_starts, sp, prop)
            }
            MatchProperty::Text => {
                JoinValFound::Found(JoinVal::Bytes(local::slice_of(source, sp)?))
            }
            MatchProperty::Op => {
                let Cand::Node { node, .. } = cand else {
                    return Ok(JoinValFound::Absent);
                };
                let NodeOperator::Present { span: osp, .. } = self.tree.operator(node) else {
                    return Ok(JoinValFound::Absent);
                };
                JoinValFound::Found(JoinVal::Bytes(local::slice_of(source, osp)?))
            }
            MatchProperty::Fact(fp) => from_join_fact(self.read_fact(cand, fp)?),
            _ => JoinValFound::Absent,
        })
    }

    pub(super) fn check_join(
        &self,
        run: &mut VmRun<'_, '_, T::Node>,
        cand: Cand<T::Node>,
        jt: &CompiledJoinTest,
    ) -> Result<Flag, WalkError> {
        let source = run.step.source;
        let rv = match jt.other {
            JoinTarget::SelfCand => {
                self.read_cand_join_val(source, run.step.line_starts, cand, jt.other_prop)?
            }
            JoinTarget::Slot(other_slot) => {
                let Some(other) = self.state.slots.iter().find(|s| s.slot == other_slot).copied()
                else {
                    return Ok(Flag::Lowered);
                };
                self.read_bound_join_val(source, run.step.line_starts, other, jt.other_prop)?
            }
        };
        let lv = self.read_cand_join_val(source, run.step.line_starts, cand, jt.self_prop)?;
        let (JoinValFound::Found(lv), JoinValFound::Found(rv)) = (lv, rv) else {
            return Ok(Flag::Lowered);
        };
        let ord = match (&lv, &rv) {
            (JoinVal::Num(a), JoinVal::Num(b)) => {
                let la = match jt.self_affix {
                    JoinAffix::Add(d) => match a.0.checked_add(d) {
                        Some(v) => v,
                        None => return Ok(Flag::Lowered),
                    },
                    _ => a.0,
                };
                let rb = match jt.other_affix {
                    JoinAffix::Add(d) => match b.0.checked_add(d) {
                        Some(v) => v,
                        None => return Ok(Flag::Lowered),
                    },
                    _ => b.0,
                };
                la.cmp(&rb)
            }
            (JoinVal::Bytes(a), JoinVal::Bytes(b)) => local::apply_join_affix(&jt.self_affix, *a)
                .0
                .cmp(local::apply_join_affix(&jt.other_affix, *b).0),
            (JoinVal::Compact(a), JoinVal::Compact(b)) => {
                local::apply_join_affix(&jt.self_affix, SourceBytes(a.as_bytes()))
                    .0
                    .cmp(local::apply_join_affix(&jt.other_affix, SourceBytes(b.as_bytes())).0)
            }
            (JoinVal::Bytes(a), JoinVal::Compact(b)) => {
                local::apply_join_affix(&jt.self_affix, *a)
                    .0
                    .cmp(local::apply_join_affix(&jt.other_affix, SourceBytes(b.as_bytes())).0)
            }
            (JoinVal::Compact(a), JoinVal::Bytes(b)) => {
                local::apply_join_affix(&jt.self_affix, SourceBytes(a.as_bytes()))
                    .0
                    .cmp(local::apply_join_affix(&jt.other_affix, *b).0)
            }
            (
                JoinVal::Float {
                    precision: FloatPrecision::Inferred(s),
                    ..
                },
                JoinVal::Float {
                    key: b,
                    precision: FloatPrecision::Single,
                },
            ) => s.as_str().cmp(b.0.as_str()),
            (
                JoinVal::Float {
                    key: a,
                    precision: FloatPrecision::Single,
                },
                JoinVal::Float {
                    precision: FloatPrecision::Inferred(s),
                    ..
                },
            ) => a.0.as_str().cmp(s.as_str()),
            (JoinVal::Float { key: a, .. }, JoinVal::Float { key: b, .. }) => a.cmp(b),
            (JoinVal::Expr(a), JoinVal::Expr(b)) => local::compare_expr_keys(a, b),
            (JoinVal::Num(_), _) => Ordering::Less,
            (_, JoinVal::Num(_)) => Ordering::Greater,
            (
                JoinVal::Bytes(_) | JoinVal::Compact(_),
                JoinVal::Float { .. } | JoinVal::Expr(_),
            ) => Ordering::Less,
            (
                JoinVal::Float { .. } | JoinVal::Expr(_),
                JoinVal::Bytes(_) | JoinVal::Compact(_),
            ) => Ordering::Greater,
            (JoinVal::Float { .. }, JoinVal::Expr(_)) => Ordering::Less,
            (JoinVal::Expr(_), JoinVal::Float { .. }) => Ordering::Greater,
        };
        Ok(local::apply_ord(jt.operator, ord))
    }
}
