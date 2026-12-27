//! Pure Stage-2 scalar expression evaluation and comparison helpers.

use super::super::errors::CompareExecError;
use super::super::schema::{
    CompareCell, CompareRow, CompiledCompareComparison, CompiledCompareExpr, CompiledCompareMatcher,
};
use super::compile_expr::encode_str_tuple;
pub(super) use super::eval_ops::{
    JoinKey, KeyCell, KeyCellOutcome, KeyOutcome, KeySide, cell_to_key, eval_join_key,
};
use super::eval_ops::{lower_cow_str, natural_key, utf8_char_len};
use ryo_language::{Flag, Offset};
use ryo_plan::pattern_plan::types::Comparison;
use std::borrow::Cow;
use std::cmp::Ordering;

/// Evaluated runtime scalar value inside Stage-2 expression evaluation.
#[derive(Debug)]
pub(super) enum EvalValue<'a> {
    /// Borrowed or owned UTF-8 text (`Text` or `File`).
    Str(Cow<'a, str>),
    /// Signed 64-bit integer.
    Num(i64),
    /// File-qualified byte span.
    Span {
        /// File path.
        file: Cow<'a, str>,
        /// Inclusive start byte offset.
        start: Offset,
        /// Exclusive end byte offset.
        end: Offset,
    },
    /// Fixed-arity tuple of scalar values.
    Tuple(Vec<Self>),
}

impl Drop for EvalValue<'_> {
    fn drop(&mut self) {
        let Self::Tuple(items) = self else {
            return;
        };
        if items.is_empty() {
            return;
        }
        let mut stack = std::mem::take(items);
        while let Some(mut node) = stack.pop() {
            if let Self::Tuple(children) = &mut node
                && !children.is_empty()
            {
                stack.append(children);
            }
        }
    }
}

/// Result of evaluating an expression that may fail to match (e.g. `capture` miss or `strip_prefix` miss).
pub(super) enum EvalOutcome<'a> {
    /// Expression produced a value.
    Value(EvalValue<'a>),
    /// Expression produced no value (comparison evaluates to false; emitted cell is `CompareCell::Absent`).
    Absent,
}

/// Row slice currently bound to indices `0..rows.len()` during Stage-2 execution.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub(super) enum BoundRow<'a> {
    /// Unassigned binding slot.
    Empty,
    /// Bound reference to one `CompareRow`.
    Row(&'a CompareRow),
}

/// Total ordering result between two `EvalValue`s (zero bare `Option`).
enum EvalOrder {
    /// Both values belong to compatible domains with the given lexicographic/scalar ordering.
    Ordered(Ordering),
    /// Incompatible types or mismatched tuple arities.
    Incomparable,
}

impl EvalValue<'_> {
    /// Convert an evaluated scalar into a hashable `KeyCell` (tuples are rejected loudly).
    pub(super) fn to_key_cell(&self) -> Result<KeyCell, CompareExecError> {
        match self {
            Self::Str(text) => Ok(KeyCell::Str(Box::from(text.as_ref()))),
            Self::Num(num) => Ok(KeyCell::Num(*num)),
            Self::Span { file, start, end } => Ok(KeyCell::Span {
                file: Box::from(file.as_ref()),
                start: *start,
                end: *end,
            }),
            Self::Tuple(_) => Err(CompareExecError::UnsupportedTupleConversion),
        }
    }

    /// Convert an evaluated value into an owned `CompareCell` for hit payload emission.
    pub(super) fn to_compare_cell(&self) -> Result<CompareCell, CompareExecError> {
        match self {
            Self::Str(text) => Ok(CompareCell::Text(Box::from(text.as_ref()))),
            Self::Num(num) => Ok(CompareCell::Number(*num)),
            Self::Span { file, start, end } => Ok(CompareCell::Span {
                file: Box::from(file.as_ref()),
                start: *start,
                end: *end,
            }),
            Self::Tuple(_) => Err(CompareExecError::UnsupportedTupleConversion),
        }
    }
}

/// Evaluate a non-compound leaf `CompiledCompareExpr` (`Column`, `Text`, `Number`) with zero stack allocation.
#[inline]
fn eval_leaf_expr<'a>(
    expr: &CompiledCompareExpr,
    rows: &[BoundRow<'a>],
) -> Result<EvalOutcome<'a>, CompareExecError> {
    match expr {
        CompiledCompareExpr::Column(col_ref) => {
            let Some(BoundRow::Row(row)) = rows.get(usize::from(col_ref.binding)) else {
                return Err(CompareExecError::ColumnOutOfBounds);
            };
            let Some(cell) = row.cells.get(usize::from(col_ref.column)) else {
                return Err(CompareExecError::ColumnOutOfBounds);
            };
            match cell {
                CompareCell::Absent => Ok(EvalOutcome::Absent),
                CompareCell::Text(text) | CompareCell::File(text) => Ok(EvalOutcome::Value(
                    EvalValue::Str(Cow::Borrowed(text.as_ref())),
                )),
                CompareCell::Number(num) => Ok(EvalOutcome::Value(EvalValue::Num(*num))),
                CompareCell::Span { file, start, end } => Ok(EvalOutcome::Value(EvalValue::Span {
                    file: Cow::Borrowed(file.as_ref()),
                    start: *start,
                    end: *end,
                })),
            }
        }
        CompiledCompareExpr::Text(text) => Ok(EvalOutcome::Value(EvalValue::Str(Cow::Owned(
            text.to_string(),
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

/// Post-order stack frame for iterative compound `CompiledCompareExpr` evaluation.
enum EvalExprFrame<'e> {
    /// Evaluate `expr` and push its value onto the stack.
    Eval(&'e CompiledCompareExpr),
    /// Combine top `count` values into `EvalValue::Tuple`.
    MakeTuple(usize),
    /// Concatenate top two `Str` values.
    Concat,
    /// Run precompiled regex capture on top `Str` value.
    Capture(&'e crate::direct_match::concepts::vm_ir::search::CompiledTextRegex),
    /// Lowercase top `Str` value.
    Lower,
    /// Strip prefix from top `Str` value.
    StripPrefix(&'e str),
    /// Strip suffix from top `Str` value.
    StripSuffix(&'e str),
    /// Count Unicode scalar values in top `Str` value.
    CharLen,
    /// Compute natural sort key of top `Str` value.
    NaturalKey,
    /// Checked addition of top two `Num` values.
    Add,
    /// Checked subtraction of top two `Num` values.
    Subtract,
}

/// Post-order value stack reducing `EvalExprFrame`s during compound expression evaluation.
struct EvalStack<'a> {
    /// Intermediate evaluated scalar and tuple values.
    vals: Vec<EvalValue<'a>>,
}

impl EvalStack<'_> {
    /// Pop the top value and apply a unary string transformation, returning `Flag::Lowered` on miss.
    fn apply_unary_str(&mut self, frame: &EvalExprFrame<'_>) -> Flag {
        let Some(mut val) = self.vals.pop() else {
            return Flag::Lowered;
        };
        let EvalValue::Str(text) = &mut val else {
            return Flag::Lowered;
        };
        match *frame {
            EvalExprFrame::Capture(regex) => match regex.capture_group_or_whole(text.as_ref()) {
                crate::direct_match::concepts::vm_ir::search::MatchedTextGroup::Text(group) => {
                    self.vals.push(EvalValue::Str(Cow::Owned(group.to_owned())));
                }
                crate::direct_match::concepts::vm_ir::search::MatchedTextGroup::Absent => {
                    return Flag::Lowered;
                }
            },
            EvalExprFrame::Lower => {
                let owned = std::mem::replace(text, Cow::Borrowed(""));
                self.vals
                    .push(EvalValue::Str(Cow::Owned(lower_cow_str(owned))));
            }
            EvalExprFrame::StripPrefix(prefix) => {
                let Some(stripped) = text.as_ref().strip_prefix(prefix) else {
                    return Flag::Lowered;
                };
                self.vals
                    .push(EvalValue::Str(Cow::Owned(stripped.to_owned())));
            }
            EvalExprFrame::StripSuffix(suffix) => {
                let Some(stripped) = text.as_ref().strip_suffix(suffix) else {
                    return Flag::Lowered;
                };
                self.vals
                    .push(EvalValue::Str(Cow::Owned(stripped.to_owned())));
            }
            EvalExprFrame::CharLen => {
                let Ok(len) = i64::try_from(utf8_char_len(text.as_ref())) else {
                    return Flag::Lowered;
                };
                self.vals.push(EvalValue::Num(len));
            }
            EvalExprFrame::NaturalKey => {
                self.vals
                    .push(EvalValue::Str(Cow::Owned(natural_key(text.as_ref()))));
            }
            EvalExprFrame::Eval(_)
            | EvalExprFrame::MakeTuple(_)
            | EvalExprFrame::Concat
            | EvalExprFrame::Add
            | EvalExprFrame::Subtract => return Flag::Lowered,
        }
        Flag::Raised
    }

    /// Apply one post-order reduction frame to `self.vals`, returning `Flag::Lowered` on `Absent`.
    fn apply_frame(&mut self, frame: &EvalExprFrame<'_>) -> Flag {
        match *frame {
            EvalExprFrame::Eval(_) => return Flag::Lowered,
            EvalExprFrame::MakeTuple(count) => {
                let Some(base) = self.vals.len().checked_sub(count) else {
                    return Flag::Lowered;
                };
                let items = self.vals.split_off(base);
                self.vals.push(EvalValue::Tuple(items));
            }
            EvalExprFrame::Concat => {
                let (Some(right_val), Some(left_val)) = (self.vals.pop(), self.vals.pop()) else {
                    return Flag::Lowered;
                };
                let (EvalValue::Str(right_str), EvalValue::Str(left_str)) = (&right_val, &left_val)
                else {
                    return Flag::Lowered;
                };
                let mut joined = String::with_capacity(left_str.len() + right_str.len());
                joined.push_str(left_str.as_ref());
                joined.push_str(right_str.as_ref());
                self.vals.push(EvalValue::Str(Cow::Owned(joined)));
            }
            EvalExprFrame::Capture(_)
            | EvalExprFrame::Lower
            | EvalExprFrame::StripPrefix(_)
            | EvalExprFrame::StripSuffix(_)
            | EvalExprFrame::CharLen
            | EvalExprFrame::NaturalKey => return self.apply_unary_str(frame),
            EvalExprFrame::Add => {
                let (Some(EvalValue::Num(right_num)), Some(EvalValue::Num(left_num))) =
                    (self.vals.pop(), self.vals.pop())
                else {
                    return Flag::Lowered;
                };
                let Some(res) = left_num.checked_add(right_num) else {
                    return Flag::Lowered;
                };
                self.vals.push(EvalValue::Num(res));
            }
            EvalExprFrame::Subtract => {
                let (Some(EvalValue::Num(right_num)), Some(EvalValue::Num(left_num))) =
                    (self.vals.pop(), self.vals.pop())
                else {
                    return Flag::Lowered;
                };
                let Some(res) = left_num.checked_sub(right_num) else {
                    return Flag::Lowered;
                };
                self.vals.push(EvalValue::Num(res));
            }
        }
        Flag::Raised
    }
}

/// Evaluate one `CompiledCompareExpr` against the currently bound row slots (zero recursion).
pub(super) fn eval_expr<'a>(
    expr: &CompiledCompareExpr,
    rows: &[BoundRow<'a>],
) -> Result<EvalOutcome<'a>, CompareExecError> {
    if matches!(
        expr,
        CompiledCompareExpr::Column(_)
            | CompiledCompareExpr::Text(_)
            | CompiledCompareExpr::Number(_)
    ) {
        return eval_leaf_expr(expr, rows);
    }
    let mut work = vec![EvalExprFrame::Eval(expr)];
    let mut stack = EvalStack {
        vals: Vec::with_capacity(4_usize),
    };
    while let Some(frame) = work.pop() {
        let EvalExprFrame::Eval(cur) = frame else {
            if stack.apply_frame(&frame) == Flag::Lowered {
                return Ok(EvalOutcome::Absent);
            }
            continue;
        };
        match cur {
            CompiledCompareExpr::Column(_)
            | CompiledCompareExpr::Text(_)
            | CompiledCompareExpr::Number(_) => match eval_leaf_expr(cur, rows)? {
                EvalOutcome::Value(val) => stack.vals.push(val),
                EvalOutcome::Absent => return Ok(EvalOutcome::Absent),
            },
            CompiledCompareExpr::Tuple(items) => {
                work.push(EvalExprFrame::MakeTuple(items.len()));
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
                work.push(EvalExprFrame::StripPrefix(prefix.as_ref()));
                work.push(EvalExprFrame::Eval(inner));
            }
            CompiledCompareExpr::StripSuffix(inner, suffix) => {
                work.push(EvalExprFrame::StripSuffix(suffix.as_ref()));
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
    match stack.vals.pop() {
        Some(val) => Ok(EvalOutcome::Value(val)),
        None => Ok(EvalOutcome::Absent),
    }
}

/// Apply a comparison operator to a standard `Ordering`.
pub(super) const fn apply_ordering(comparison: Comparison, ord: Ordering) -> Flag {
    let matched = match comparison {
        Comparison::Equal => matches!(ord, Ordering::Equal),
        Comparison::Unequal => !matches!(ord, Ordering::Equal),
        Comparison::Less => matches!(ord, Ordering::Less),
        Comparison::AtMost => !matches!(ord, Ordering::Greater),
        Comparison::Greater => matches!(ord, Ordering::Greater),
        Comparison::AtLeast => !matches!(ord, Ordering::Less),
        Comparison::Matches
        | Comparison::Excludes
        | Comparison::In
        | Comparison::NotIn
        | Comparison::StartsWith
        | Comparison::NotStartsWith
        | Comparison::EndsWith
        | Comparison::NotEndsWith
        | Comparison::Glob
        | Comparison::NotGlob => false,
    };
    if matched { Flag::Raised } else { Flag::Lowered }
}

/// Compute genuine scalar or lexicographic tuple ordering between two evaluated values (iterative).
fn order_eval_values(lhs: &EvalValue<'_>, rhs: &EvalValue<'_>) -> EvalOrder {
    match (lhs, rhs) {
        (EvalValue::Str(left_str), EvalValue::Str(right_str)) => {
            return EvalOrder::Ordered(left_str.as_ref().cmp(right_str.as_ref()));
        }
        (EvalValue::Num(left_num), EvalValue::Num(right_num)) => {
            return EvalOrder::Ordered(left_num.cmp(right_num));
        }
        (
            EvalValue::Span {
                file: lf,
                start: ls,
                end: le,
            },
            EvalValue::Span {
                file: rf,
                start: rs,
                end: re,
            },
        ) => {
            return EvalOrder::Ordered((lf.as_ref(), ls.0, le.0).cmp(&(rf.as_ref(), rs.0, re.0)));
        }
        (EvalValue::Tuple(_), EvalValue::Tuple(_)) => {}
        _ => return EvalOrder::Incomparable,
    }
    let mut stack = vec![(lhs, rhs)];
    while let Some((cur_l, cur_r)) = stack.pop() {
        match (cur_l, cur_r) {
            (EvalValue::Str(left_str), EvalValue::Str(right_str)) => {
                let ord = left_str.as_ref().cmp(right_str.as_ref());
                if ord != Ordering::Equal {
                    return EvalOrder::Ordered(ord);
                }
            }
            (EvalValue::Num(left_num), EvalValue::Num(right_num)) => {
                let ord = left_num.cmp(right_num);
                if ord != Ordering::Equal {
                    return EvalOrder::Ordered(ord);
                }
            }
            (
                EvalValue::Span {
                    file: lf,
                    start: ls,
                    end: le,
                },
                EvalValue::Span {
                    file: rf,
                    start: rs,
                    end: re,
                },
            ) => {
                let ord = (lf.as_ref(), ls.0, le.0).cmp(&(rf.as_ref(), rs.0, re.0));
                if ord != Ordering::Equal {
                    return EvalOrder::Ordered(ord);
                }
            }
            (EvalValue::Tuple(left_items), EvalValue::Tuple(right_items)) => {
                if left_items.len() != right_items.len() {
                    return EvalOrder::Incomparable;
                }
                stack.extend(left_items.iter().zip(right_items).rev());
            }
            _ => return EvalOrder::Incomparable,
        }
    }
    EvalOrder::Ordered(Ordering::Equal)
}

/// Compare two evaluated values with a scalar or lexicographic tuple comparison operator.
fn compare_eval_values(comparison: Comparison, lhs: &EvalValue<'_>, rhs: &EvalValue<'_>) -> Flag {
    match (comparison, lhs, rhs) {
        (
            Comparison::StartsWith | Comparison::NotStartsWith,
            EvalValue::Str(left_str),
            EvalValue::Str(right_str),
        ) => {
            let hit = left_str.as_ref().starts_with(right_str.as_ref());
            let want = comparison == Comparison::StartsWith;
            if hit == want {
                Flag::Raised
            } else {
                Flag::Lowered
            }
        }
        (
            Comparison::EndsWith | Comparison::NotEndsWith,
            EvalValue::Str(left_str),
            EvalValue::Str(right_str),
        ) => {
            let hit = left_str.as_ref().ends_with(right_str.as_ref());
            let want = comparison == Comparison::EndsWith;
            if hit == want {
                Flag::Raised
            } else {
                Flag::Lowered
            }
        }
        _ => match order_eval_values(lhs, rhs) {
            EvalOrder::Ordered(ord) => apply_ordering(comparison, ord),
            EvalOrder::Incomparable => Flag::Lowered,
        },
    }
}

/// Evaluate one precompiled `CompiledCompareComparison` against bound rows.
pub(super) fn eval_comparison(
    comp: &CompiledCompareComparison,
    rows: &[BoundRow<'_>],
) -> Result<Flag, CompareExecError> {
    let EvalOutcome::Value(left_val) = eval_expr(&comp.left, rows)? else {
        return Ok(Flag::Lowered);
    };
    match &comp.matcher {
        CompiledCompareMatcher::Scalar(rhs_expr) => {
            let EvalOutcome::Value(right_val) = eval_expr(rhs_expr, rows)? else {
                return Ok(Flag::Lowered);
            };
            Ok(compare_eval_values(comp.comparison, &left_val, &right_val))
        }
        CompiledCompareMatcher::Regex(regex) => {
            let EvalValue::Str(text) = &left_val else {
                return Ok(Flag::Lowered);
            };
            let matched = regex.is_match(text.as_ref()) == Flag::Raised;
            let want = matches!(comp.comparison, Comparison::Matches | Comparison::Glob);
            Ok(if matched == want {
                Flag::Raised
            } else {
                Flag::Lowered
            })
        }
        CompiledCompareMatcher::NeverMatch => {
            let EvalValue::Str(_) = &left_val else {
                return Ok(Flag::Lowered);
            };
            let want = matches!(comp.comparison, Comparison::Matches | Comparison::Glob);
            Ok(if want { Flag::Lowered } else { Flag::Raised })
        }
        CompiledCompareMatcher::TextSet(set) => {
            let EvalValue::Str(text) = &left_val else {
                return Ok(Flag::Lowered);
            };
            let hit = set.contains(text.as_ref());
            let want = comp.comparison == Comparison::In;
            Ok(if hit == want {
                Flag::Raised
            } else {
                Flag::Lowered
            })
        }
        CompiledCompareMatcher::NumberSet(set) => {
            let EvalValue::Num(num) = &left_val else {
                return Ok(Flag::Lowered);
            };
            let hit = set.contains(num);
            let want = comp.comparison == Comparison::In;
            Ok(if hit == want {
                Flag::Raised
            } else {
                Flag::Lowered
            })
        }
        CompiledCompareMatcher::TupleSet(set) => {
            let EvalValue::Tuple(items) = &left_val else {
                return Ok(Flag::Lowered);
            };
            let mut refs = Vec::with_capacity(items.len());
            for item in items {
                let EvalValue::Str(text) = item else {
                    return Ok(Flag::Lowered);
                };
                refs.push(text.as_ref());
            }
            let encoded = encode_str_tuple(&refs);
            let hit = set.contains(encoded.as_ref());
            let want = comp.comparison == Comparison::In;
            Ok(if hit == want {
                Flag::Raised
            } else {
                Flag::Lowered
            })
        }
    }
}
