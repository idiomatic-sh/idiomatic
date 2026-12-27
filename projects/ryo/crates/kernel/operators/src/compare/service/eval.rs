//! Pure Stage-2 scalar expression evaluation, join-key normalization, and comparison helpers.

use super::super::errors::CompareExecError;
use super::super::schema::{
    CompareCell, CompareRow, CompiledCompareComparison, CompiledCompareExpr,
    CompiledCompareMatcher, CompiledJoinKeyPair,
};
use super::compile_expr::encode_str_tuple;
use ryo_language::{Flag, Offset};
use ryo_plan::pattern_plan::types::Comparison;
use std::borrow::Cow;
use std::cmp::Ordering;

/// Normalized hashable key cell (`Text` and `File` share `KeyCell::Str` for cross-column joins).
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(super) enum KeyCell {
    /// UTF-8 string value (normalized from `CompareCell::Text` or `CompareCell::File`).
    Str(Box<str>),
    /// Signed 64-bit integer value.
    Num(i64),
    /// File-qualified byte span.
    Span {
        /// File path.
        file: Box<str>,
        /// Inclusive start byte offset.
        start: Offset,
        /// Exclusive end byte offset.
        end: Offset,
    },
}

/// Outcome of converting a `CompareCell` into a hashable `KeyCell`.
pub(super) enum KeyCellOutcome {
    /// Cell had a concrete hashable value.
    Cell(KeyCell),
    /// Cell was `CompareCell::Absent`.
    Absent,
}

/// Composite hash key over one or more equi-join key expressions.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(super) struct JoinKey(pub(super) Box<[KeyCell]>);

/// Evaluated runtime scalar value inside Stage-2 expression evaluation.
#[derive(Clone, Debug)]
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

/// Result of evaluating an expression that may fail to match (e.g. `capture` miss or `strip_prefix` miss).
pub(super) enum EvalOutcome<'a> {
    /// Expression produced a value.
    Value(EvalValue<'a>),
    /// Expression produced no value (comparison evaluates to false; emitted cell is `CompareCell::Absent`).
    Absent,
}

/// Result of computing a composite hash key over a row tuple.
pub(super) enum KeyOutcome {
    /// Every key expression produced a concrete key cell.
    Ready(JoinKey),
    /// At least one key expression was absent (row cannot participate in the equi-join).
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
    pub(super) fn into_key_cell(self) -> Result<KeyCell, CompareExecError> {
        match self {
            Self::Str(text) => Ok(KeyCell::Str(Box::from(text.as_ref()))),
            Self::Num(num) => Ok(KeyCell::Num(num)),
            Self::Span { file, start, end } => Ok(KeyCell::Span {
                file: Box::from(file.as_ref()),
                start,
                end,
            }),
            Self::Tuple(_) => Err(CompareExecError::UnsupportedTupleConversion),
        }
    }

    /// Convert an evaluated value into an owned `CompareCell` for hit payload emission.
    pub(super) fn into_compare_cell(self) -> Result<CompareCell, CompareExecError> {
        match self {
            Self::Str(text) => Ok(CompareCell::Text(Box::from(text.as_ref()))),
            Self::Num(num) => Ok(CompareCell::Number(num)),
            Self::Span { file, start, end } => Ok(CompareCell::Span {
                file: Box::from(file.as_ref()),
                start,
                end,
            }),
            Self::Tuple(_) => Err(CompareExecError::UnsupportedTupleConversion),
        }
    }
}

/// Normalize one `CompareCell` into a `KeyCell`, preserving explicit `Absent`.
pub(super) fn cell_to_key(cell: &CompareCell) -> KeyCellOutcome {
    match cell {
        CompareCell::Absent => KeyCellOutcome::Absent,
        CompareCell::Text(text) | CompareCell::File(text) => {
            KeyCellOutcome::Cell(KeyCell::Str(text.clone()))
        }
        CompareCell::Number(num) => KeyCellOutcome::Cell(KeyCell::Num(*num)),
        CompareCell::Span { file, start, end } => KeyCellOutcome::Cell(KeyCell::Span {
            file: file.clone(),
            start: *start,
            end: *end,
        }),
    }
}

/// Convert a 4-bit nibble into its lowercase ASCII hex character.
#[inline]
fn hex_nibble_char(nibble: u8) -> char {
    let masked = nibble & 0x0f_u8;
    if masked < 10_u8 {
        char::from(b'0' + masked)
    } else {
        char::from(b'a' + (masked - 10_u8))
    }
}

/// Scan one contiguous ASCII digit run starting at `*pos` and append its length-prefixed natural key
/// directly into `out` without any intermediate `format!` heap allocation.
fn append_natural_digit_run(raw: &str, bytes: &[u8], pos: &mut usize, out: &mut String) {
    let start = *pos;
    while bytes.get(*pos).is_some_and(u8::is_ascii_digit) {
        *pos += 1_usize;
    }
    let run = raw.get(start..*pos).unwrap_or("0");
    let sig = run.trim_start_matches('0');
    let digits = if sig.is_empty() { "0" } else { sig };
    let len_u32 = u32::try_from(digits.len()).unwrap_or(u32::MAX);
    let [b0, b1, b2, b3] = len_u32.to_be_bytes();
    out.push('\x01');
    out.push(hex_nibble_char(b0 >> 4_u8));
    out.push(hex_nibble_char(b0));
    out.push(hex_nibble_char(b1 >> 4_u8));
    out.push(hex_nibble_char(b1));
    out.push(hex_nibble_char(b2 >> 4_u8));
    out.push(hex_nibble_char(b2));
    out.push(hex_nibble_char(b3 >> 4_u8));
    out.push(hex_nibble_char(b3));
    out.push_str(digits);
    out.push('\x00');
}

/// Compute natural sort key encoding embedded ASCII digit runs numerically.
fn natural_key(raw: &str) -> String {
    let bytes = raw.as_bytes();
    let mut out = String::with_capacity(raw.len() + 16_usize);
    let mut pos = 0_usize;
    while let Some(&byte) = bytes.get(pos) {
        if byte.is_ascii_digit() {
            append_natural_digit_run(raw, bytes, &mut pos, &mut out);
        } else if let Some(ch) = raw.get(pos..).and_then(|rest| rest.chars().next()) {
            out.push(ch);
            pos += ch.len_utf8();
        } else {
            pos += 1_usize;
        }
    }
    out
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

/// Lowercase a borrowed or owned UTF-8 string in place when ASCII-owned or in one pass otherwise.
fn lower_cow_str(text: Cow<'_, str>) -> String {
    if text.is_ascii() {
        let mut buf = text.into_owned();
        buf.make_ascii_lowercase();
        buf
    } else {
        let mut buf = String::with_capacity(text.len());
        for ch in text.chars() {
            buf.extend(ch.to_lowercase());
        }
        buf
    }
}

/// Count Unicode scalar values in a valid UTF-8 string without scanning when ASCII.
fn utf8_char_len(text: &str) -> usize {
    if text.is_ascii() {
        text.len()
    } else {
        text.bytes()
            .filter(|&byte| (byte & 0b1100_0000) != 0b1000_0000)
            .count()
    }
}

/// Apply one post-order reduction frame to `vals`, returning `Flag::Lowered` on `Absent`.
fn apply_expr_frame<'a>(frame: &EvalExprFrame<'_>, vals: &mut Vec<EvalValue<'a>>) -> Flag {
    match *frame {
        EvalExprFrame::Eval(_) => return Flag::Lowered,
        EvalExprFrame::MakeTuple(count) => {
            let Some(base) = vals.len().checked_sub(count) else {
                return Flag::Lowered;
            };
            let items: Vec<EvalValue<'a>> = vals.drain(base..).collect();
            vals.push(EvalValue::Tuple(items));
        }
        EvalExprFrame::Concat => {
            let (Some(EvalValue::Str(right_str)), Some(EvalValue::Str(left_str))) =
                (vals.pop(), vals.pop())
            else {
                return Flag::Lowered;
            };
            let mut joined = String::with_capacity(left_str.len() + right_str.len());
            joined.push_str(left_str.as_ref());
            joined.push_str(right_str.as_ref());
            vals.push(EvalValue::Str(Cow::Owned(joined)));
        }
        EvalExprFrame::Capture(regex) => {
            let Some(EvalValue::Str(text)) = vals.pop() else {
                return Flag::Lowered;
            };
            match regex.capture_group_or_whole(text.as_ref()) {
                crate::direct_match::concepts::vm_ir::search::MatchedTextGroup::Text(group) => {
                    vals.push(EvalValue::Str(Cow::Owned(group.to_owned())));
                }
                crate::direct_match::concepts::vm_ir::search::MatchedTextGroup::Absent => {
                    return Flag::Lowered;
                }
            }
        }
        EvalExprFrame::Lower => {
            let Some(EvalValue::Str(text)) = vals.pop() else {
                return Flag::Lowered;
            };
            vals.push(EvalValue::Str(Cow::Owned(lower_cow_str(text))));
        }
        EvalExprFrame::StripPrefix(prefix) => {
            let Some(EvalValue::Str(text)) = vals.pop() else {
                return Flag::Lowered;
            };
            let Some(stripped) = text.as_ref().strip_prefix(prefix) else {
                return Flag::Lowered;
            };
            vals.push(EvalValue::Str(Cow::Owned(stripped.to_owned())));
        }
        EvalExprFrame::StripSuffix(suffix) => {
            let Some(EvalValue::Str(text)) = vals.pop() else {
                return Flag::Lowered;
            };
            let Some(stripped) = text.as_ref().strip_suffix(suffix) else {
                return Flag::Lowered;
            };
            vals.push(EvalValue::Str(Cow::Owned(stripped.to_owned())));
        }
        EvalExprFrame::CharLen => {
            let Some(EvalValue::Str(text)) = vals.pop() else {
                return Flag::Lowered;
            };
            let Ok(len) = i64::try_from(utf8_char_len(text.as_ref())) else {
                return Flag::Lowered;
            };
            vals.push(EvalValue::Num(len));
        }
        EvalExprFrame::NaturalKey => {
            let Some(EvalValue::Str(text)) = vals.pop() else {
                return Flag::Lowered;
            };
            vals.push(EvalValue::Str(Cow::Owned(natural_key(text.as_ref()))));
        }
        EvalExprFrame::Add => {
            let (Some(EvalValue::Num(right_num)), Some(EvalValue::Num(left_num))) =
                (vals.pop(), vals.pop())
            else {
                return Flag::Lowered;
            };
            let Some(res) = left_num.checked_add(right_num) else {
                return Flag::Lowered;
            };
            vals.push(EvalValue::Num(res));
        }
        EvalExprFrame::Subtract => {
            let (Some(EvalValue::Num(right_num)), Some(EvalValue::Num(left_num))) =
                (vals.pop(), vals.pop())
            else {
                return Flag::Lowered;
            };
            let Some(res) = left_num.checked_sub(right_num) else {
                return Flag::Lowered;
            };
            vals.push(EvalValue::Num(res));
        }
    }
    Flag::Raised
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
    let mut vals: Vec<EvalValue<'a>> = Vec::with_capacity(4);
    while let Some(frame) = work.pop() {
        let EvalExprFrame::Eval(cur) = frame else {
            if apply_expr_frame(&frame, &mut vals) == Flag::Lowered {
                return Ok(EvalOutcome::Absent);
            }
            continue;
        };
        match cur {
            CompiledCompareExpr::Column(_)
            | CompiledCompareExpr::Text(_)
            | CompiledCompareExpr::Number(_) => match eval_leaf_expr(cur, rows)? {
                EvalOutcome::Value(val) => vals.push(val),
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
    match vals.pop() {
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
            let EvalValue::Str(text) = left_val else {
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
            let EvalValue::Str(_) = left_val else {
                return Ok(Flag::Lowered);
            };
            let want = matches!(comp.comparison, Comparison::Matches | Comparison::Glob);
            Ok(if want { Flag::Lowered } else { Flag::Raised })
        }
        CompiledCompareMatcher::TextSet(set) => {
            let EvalValue::Str(text) = left_val else {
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
            let EvalValue::Num(num) = left_val else {
                return Ok(Flag::Lowered);
            };
            let hit = set.contains(&num);
            let want = comp.comparison == Comparison::In;
            Ok(if hit == want {
                Flag::Raised
            } else {
                Flag::Lowered
            })
        }
        CompiledCompareMatcher::TupleSet(set) => {
            let EvalValue::Tuple(items) = left_val else {
                return Ok(Flag::Lowered);
            };
            let mut refs = Vec::with_capacity(items.len());
            for item in &items {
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

/// Evaluate either the `probe_expr` or `build_expr` side of every key pair to form a composite `JoinKey`.
#[derive(Clone, Copy)]
pub(super) enum KeySide {
    /// Evaluate `pair.probe_expr` against outer/joined rows.
    Probe,
    /// Evaluate `pair.build_expr` against the newly indexed row.
    Build,
}

/// Compute a composite `JoinKey` for one row binding state.
pub(super) fn eval_join_key(
    key_pairs: &[CompiledJoinKeyPair],
    side: KeySide,
    rows: &[BoundRow<'_>],
) -> Result<KeyOutcome, CompareExecError> {
    let mut cells = Vec::with_capacity(key_pairs.len());
    for pair in key_pairs {
        let expr = match side {
            KeySide::Probe => &pair.probe_expr,
            KeySide::Build => &pair.build_expr,
        };
        match eval_expr(expr, rows)? {
            EvalOutcome::Value(val) => cells.push(val.into_key_cell()?),
            EvalOutcome::Absent => return Ok(KeyOutcome::Absent),
        }
    }
    Ok(KeyOutcome::Ready(JoinKey(cells.into_boxed_slice())))
}
