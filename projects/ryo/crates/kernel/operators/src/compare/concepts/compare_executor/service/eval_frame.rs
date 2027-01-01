//! Stage-2 leaf reads, single-frame post-order reductions, and `EvalValue` cell conversions.

use super::super::super::super::errors::ExecError;
use super::super::super::super::schema::EvalCell;
use super::super::super::ir::schema::{
    ArityCount, CompareTextSlice, CompiledCompareExpr, ScalarInt, TextCow, TextKey,
};
use super::super::schema::EvalValue;
use super::super::types::{BoundRow, EvalExprFrame, EvalOutcome, EvalValStack, KeyCell};
use super::ops;
use crate::direct_match::concepts::vm_search::schema::MatchedTextGroup;
use ryo_language::Flag;
use std::borrow::Cow;
use std::mem;

/// Convert an evaluated scalar `EvalValue` into a hashable `KeyCell` (rejects tuples loudly).
pub(super) fn eval_value_to_key_cell(val: &EvalValue<'_>) -> Result<KeyCell, ExecError> {
    match val {
        EvalValue::Str(text) => Ok(KeyCell::Str(TextKey(Box::from(text.0.as_ref())))),
        EvalValue::Num(num) => Ok(KeyCell::Num(*num)),
        EvalValue::Span { file, start, end } => Ok(KeyCell::Span {
            file: TextKey(Box::from(file.0.as_ref())),
            start: *start,
            end: *end,
        }),
        EvalValue::Witness(id) => Ok(KeyCell::Witness(*id)),
        EvalValue::Tuple(_) => Err(ExecError::UnsupportedTupleConversion),
    }
}

/// Convert an evaluated scalar `EvalValue` into an owned `EvalCell` for hit payload emission.
pub(super) fn eval_value_to_compare_cell(val: &EvalValue<'_>) -> Result<EvalCell, ExecError> {
    match val {
        EvalValue::Str(text) => Ok(EvalCell::Text(Box::from(text.0.as_ref()))),
        EvalValue::Num(num) => Ok(EvalCell::Number(num.0)),
        EvalValue::Span { file, start, end } => Ok(EvalCell::Span {
            file: Box::from(file.0.as_ref()),
            start: *start,
            end: *end,
        }),
        EvalValue::Witness(id) => Ok(EvalCell::Witness(*id)),
        EvalValue::Tuple(_) => Err(ExecError::UnsupportedTupleConversion),
    }
}

/// Zero-allocation fast path evaluating leaf expressions (`Column`, `Text`, `Number`).
pub(super) fn eval_leaf<'a>(
    expr: &CompiledCompareExpr,
    rows: &[BoundRow<'a>],
) -> Result<EvalOutcome<'a>, ExecError> {
    match expr {
        CompiledCompareExpr::Column(col_ref) => {
            let Some(BoundRow::Row(row)) = rows.get(usize::from(col_ref.binding)) else {
                return Err(ExecError::ColumnOutOfBounds);
            };
            let Some(cell) = row.cells.get(usize::from(col_ref.column)) else {
                return Err(ExecError::ColumnOutOfBounds);
            };
            match cell {
                EvalCell::Absent => Ok(EvalOutcome::Absent),
                EvalCell::Text(text) | EvalCell::File(text) => Ok(EvalOutcome::Value(
                    EvalValue::Str(TextCow(Cow::Borrowed(text.as_ref()))),
                )),
                EvalCell::Number(num) => Ok(EvalOutcome::Value(EvalValue::Num(ScalarInt(*num)))),
                EvalCell::Span { file, start, end } => Ok(EvalOutcome::Value(EvalValue::Span {
                    file: TextCow(Cow::Borrowed(file.as_ref())),
                    start: *start,
                    end: *end,
                })),
                EvalCell::Witness(id) => Ok(EvalOutcome::Value(EvalValue::Witness(*id))),
            }
        }
        CompiledCompareExpr::Text(text) => Ok(EvalOutcome::Value(EvalValue::Str(TextCow(
            Cow::Owned(text.0.to_string()),
        )))),
        CompiledCompareExpr::Number(num) => Ok(EvalOutcome::Value(EvalValue::Num(*num))),
        CompiledCompareExpr::Tuple(_)
        | CompiledCompareExpr::Concat(..)
        | CompiledCompareExpr::Capture(..)
        | CompiledCompareExpr::Lower(_)
        | CompiledCompareExpr::StripPrefix(..)
        | CompiledCompareExpr::StripSuffix(..)
        | CompiledCompareExpr::CharLen(_)
        | CompiledCompareExpr::NaturalKey(_)
        | CompiledCompareExpr::Add(..)
        | CompiledCompareExpr::Subtract(..) => Ok(EvalOutcome::Absent),
    }
}

impl EvalValStack<'_> {
    /// Apply one unary string transformation frame onto the top of `self`.
    fn apply_unary_str(&mut self, frame: &EvalExprFrame<'_>) -> Flag {
        let Some(mut val) = self.0.pop() else {
            return Flag::Lowered;
        };
        let EvalValue::Str(text) = &mut val else {
            return Flag::Lowered;
        };
        match *frame {
            EvalExprFrame::Capture(regex) => {
                let captured = match regex.0.captures(text.0.as_ref()) {
                    Some(caps) => {
                        let target = if regex.0.captures_len() > 1 { 1 } else { 0 };
                        match caps.get(target) {
                            Some(group) => MatchedTextGroup::Text(group.as_str()),
                            None => MatchedTextGroup::Absent,
                        }
                    }
                    None => MatchedTextGroup::Absent,
                };
                match captured {
                    MatchedTextGroup::Text(group) => {
                        self.0
                            .push(EvalValue::Str(TextCow(Cow::Owned(group.to_owned()))));
                    }
                    MatchedTextGroup::Absent => return Flag::Lowered,
                }
            }
            EvalExprFrame::Lower => {
                let owned = mem::replace(text, TextCow(Cow::Owned(String::new())));
                let lowered = ops::lower_text(owned);
                self.0.push(EvalValue::Str(TextCow(Cow::Owned(lowered.0))));
            }
            EvalExprFrame::StripPrefix(prefix) => {
                let Some(stripped) = text.0.as_ref().strip_prefix(prefix.0) else {
                    return Flag::Lowered;
                };
                self.0
                    .push(EvalValue::Str(TextCow(Cow::Owned(stripped.to_owned()))));
            }
            EvalExprFrame::StripSuffix(suffix) => {
                let Some(stripped) = text.0.as_ref().strip_suffix(suffix.0) else {
                    return Flag::Lowered;
                };
                self.0
                    .push(EvalValue::Str(TextCow(Cow::Owned(stripped.to_owned()))));
            }
            EvalExprFrame::CharLen => {
                let char_len = ops::utf8_char_len(CompareTextSlice(text.0.as_ref()));
                let Ok(len) = i64::try_from(char_len.0) else {
                    return Flag::Lowered;
                };
                self.0.push(EvalValue::Num(ScalarInt(len)));
            }
            EvalExprFrame::NaturalKey => {
                let encoded = ops::natural_key(CompareTextSlice(text.0.as_ref()));
                self.0.push(EvalValue::Str(TextCow(Cow::Owned(encoded.0))));
            }
            EvalExprFrame::Eval(_)
            | EvalExprFrame::MakeTuple(_)
            | EvalExprFrame::Concat
            | EvalExprFrame::Add
            | EvalExprFrame::Subtract => return Flag::Lowered,
        }
        Flag::Raised
    }
}

/// Apply one post-order reduction frame onto the evaluation value stack.
pub(super) fn apply_eval_frame(frame: &EvalExprFrame<'_>, vals: &mut EvalValStack<'_>) -> Flag {
    match *frame {
        EvalExprFrame::Eval(_) => return Flag::Lowered,
        EvalExprFrame::MakeTuple(count) => {
            let Some(base) = vals.0.len().checked_sub(count.0) else {
                return Flag::Lowered;
            };
            let items = vals.0.split_off(base);
            vals.0.push(EvalValue::Tuple(items));
        }
        EvalExprFrame::Concat => {
            let (Some(right_val), Some(left_val)) = (vals.0.pop(), vals.0.pop()) else {
                return Flag::Lowered;
            };
            let (EvalValue::Str(right_str), EvalValue::Str(left_str)) = (&right_val, &left_val)
            else {
                return Flag::Lowered;
            };
            let mut joined = String::with_capacity(left_str.0.len() + right_str.0.len());
            joined.push_str(left_str.0.as_ref());
            joined.push_str(right_str.0.as_ref());
            vals.0.push(EvalValue::Str(TextCow(Cow::Owned(joined))));
        }
        EvalExprFrame::Capture(_)
        | EvalExprFrame::Lower
        | EvalExprFrame::StripPrefix(_)
        | EvalExprFrame::StripSuffix(_)
        | EvalExprFrame::CharLen
        | EvalExprFrame::NaturalKey => return vals.apply_unary_str(frame),
        EvalExprFrame::Add => {
            let (Some(EvalValue::Num(right_num)), Some(EvalValue::Num(left_num))) =
                (vals.0.pop(), vals.0.pop())
            else {
                return Flag::Lowered;
            };
            let Some(res) = left_num.0.checked_add(right_num.0) else {
                return Flag::Lowered;
            };
            vals.0.push(EvalValue::Num(ScalarInt(res)));
        }
        EvalExprFrame::Subtract => {
            let (Some(EvalValue::Num(right_num)), Some(EvalValue::Num(left_num))) =
                (vals.0.pop(), vals.0.pop())
            else {
                return Flag::Lowered;
            };
            let Some(res) = left_num.0.checked_sub(right_num.0) else {
                return Flag::Lowered;
            };
            vals.0.push(EvalValue::Num(ScalarInt(res)));
        }
    }
    Flag::Raised
}

/// Expand one non-leaf `CompiledCompareExpr` onto `work`.
pub(super) fn push_compound_expr<'e>(
    cur: &'e CompiledCompareExpr,
    work: &mut Vec<EvalExprFrame<'e>>,
) {
    match cur {
        CompiledCompareExpr::Column(_)
        | CompiledCompareExpr::Text(_)
        | CompiledCompareExpr::Number(_) => {}
        CompiledCompareExpr::Tuple(items) => {
            work.push(EvalExprFrame::MakeTuple(ArityCount(items.len())));
            work.extend(items.iter().rev().map(EvalExprFrame::Eval));
        }
        CompiledCompareExpr::Concat(lhs, rhs) => {
            work.push(EvalExprFrame::Concat);
            work.push(EvalExprFrame::Eval(rhs));
            work.push(EvalExprFrame::Eval(lhs));
        }
        CompiledCompareExpr::Capture(inner, regex) => {
            work.push(EvalExprFrame::Capture(regex.as_ref()));
            work.push(EvalExprFrame::Eval(inner));
        }
        CompiledCompareExpr::Lower(inner) => {
            work.push(EvalExprFrame::Lower);
            work.push(EvalExprFrame::Eval(inner));
        }
        CompiledCompareExpr::StripPrefix(inner, prefix) => {
            work.push(EvalExprFrame::StripPrefix(CompareTextSlice(
                prefix.0.as_ref(),
            )));
            work.push(EvalExprFrame::Eval(inner));
        }
        CompiledCompareExpr::StripSuffix(inner, suffix) => {
            work.push(EvalExprFrame::StripSuffix(CompareTextSlice(
                suffix.0.as_ref(),
            )));
            work.push(EvalExprFrame::Eval(inner));
        }
        CompiledCompareExpr::CharLen(inner) => {
            work.push(EvalExprFrame::CharLen);
            work.push(EvalExprFrame::Eval(inner));
        }
        CompiledCompareExpr::NaturalKey(inner) => {
            work.push(EvalExprFrame::NaturalKey);
            work.push(EvalExprFrame::Eval(inner));
        }
        CompiledCompareExpr::Add(lhs, rhs) => {
            work.push(EvalExprFrame::Add);
            work.push(EvalExprFrame::Eval(rhs));
            work.push(EvalExprFrame::Eval(lhs));
        }
        CompiledCompareExpr::Subtract(lhs, rhs) => {
            work.push(EvalExprFrame::Subtract);
            work.push(EvalExprFrame::Eval(rhs));
            work.push(EvalExprFrame::Eval(lhs));
        }
    }
}
