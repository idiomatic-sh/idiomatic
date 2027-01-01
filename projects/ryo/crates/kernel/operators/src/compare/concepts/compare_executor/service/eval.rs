//! Stage-2 scalar/tuple ordering, comparison evaluation, and composite join-key extraction.

use super::super::super::super::errors::ExecError;
use super::super::super::ir::schema::{
    CompareTextSlice, CompiledCompareComparison, CompiledCompareMatcher, CompiledJoinKeyPair,
};
use super::super::schema::EvalValue;
use super::super::types::{
    BoundRow, EvalOrder, EvalOutcome, EvalScratch, EvalValStack, JoinKey, KeyOutcome, KeySide,
};
use super::{eval_frame, eval_step, ops};
use ryo_language::Flag;
use ryo_plan::pattern_plan::types::Comparison;
use std::cmp::Ordering;

/// Apply a `Comparison` operator to an `Ordering`.
pub(super) fn apply_ordering(comparison: Comparison, ord: Ordering) -> Flag {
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

/// Compare two `EvalValue`s lexicographically without recursion.
fn compare_eval_values(lhs: &EvalValue<'_>, rhs: &EvalValue<'_>) -> EvalOrder {
    match (lhs, rhs) {
        (EvalValue::Str(left_str), EvalValue::Str(right_str)) => {
            return EvalOrder::Ordered(left_str.0.as_ref().cmp(right_str.0.as_ref()));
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
            return EvalOrder::Ordered((lf.0.as_ref(), ls.0, le.0).cmp(&(
                rf.0.as_ref(),
                rs.0,
                re.0,
            )));
        }
        (EvalValue::Witness(lhs_id), EvalValue::Witness(rhs_id)) => {
            return EvalOrder::Ordered(lhs_id.cmp(rhs_id));
        }
        (EvalValue::Tuple(_), EvalValue::Tuple(_)) => {}
        _ => return EvalOrder::Incomparable,
    }
    let mut stack = vec![(lhs, rhs)];
    while let Some((cur_l, cur_r)) = stack.pop() {
        match (cur_l, cur_r) {
            (EvalValue::Str(left_str), EvalValue::Str(right_str)) => {
                let ord = left_str.0.as_ref().cmp(right_str.0.as_ref());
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
                let ord = (lf.0.as_ref(), ls.0, le.0).cmp(&(rf.0.as_ref(), rs.0, re.0));
                if ord != Ordering::Equal {
                    return EvalOrder::Ordered(ord);
                }
            }
            (EvalValue::Witness(lhs_id), EvalValue::Witness(rhs_id)) => {
                let ord = lhs_id.cmp(rhs_id);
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

/// Evaluate a scalar/tuple comparison operator against two already-evaluated values.
fn compare_scalars(
    comparison: Comparison,
    left_val: &EvalValue<'_>,
    right_val: &EvalValue<'_>,
) -> Flag {
    match (comparison, left_val, right_val) {
        (
            Comparison::StartsWith | Comparison::NotStartsWith,
            EvalValue::Str(left_str),
            EvalValue::Str(right_str),
        ) => {
            let hit = left_str.0.as_ref().starts_with(right_str.0.as_ref());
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
            let hit = left_str.0.as_ref().ends_with(right_str.0.as_ref());
            let want = comparison == Comparison::EndsWith;
            if hit == want {
                Flag::Raised
            } else {
                Flag::Lowered
            }
        }
        _ => match compare_eval_values(left_val, right_val) {
            EvalOrder::Ordered(ord) => apply_ordering(comparison, ord),
            EvalOrder::Incomparable => Flag::Lowered,
        },
    }
}

/// Evaluate one precompiled `CompiledCompareComparison` against `rows`.
pub(super) fn eval_comparison(
    comp: &CompiledCompareComparison,
    rows: &[BoundRow<'_>],
) -> Result<Flag, ExecError> {
    let EvalOutcome::Value(left_val) = eval_step::eval_expr(&comp.left, rows)? else {
        return Ok(Flag::Lowered);
    };
    let matched = match &comp.matcher {
        CompiledCompareMatcher::Scalar(rhs_expr) => {
            let EvalOutcome::Value(right_val) = eval_step::eval_expr(rhs_expr, rows)? else {
                return Ok(Flag::Lowered);
            };
            compare_scalars(comp.comparison, &left_val, &right_val)
        }
        CompiledCompareMatcher::Regex(regex) => {
            let EvalValue::Str(text) = &left_val else {
                return Ok(Flag::Lowered);
            };
            let hit = regex.0.is_match(text.0.as_ref());
            let want = matches!(comp.comparison, Comparison::Matches | Comparison::Glob);
            if hit == want {
                Flag::Raised
            } else {
                Flag::Lowered
            }
        }
        CompiledCompareMatcher::NeverMatch => {
            let EvalValue::Str(_) = &left_val else {
                return Ok(Flag::Lowered);
            };
            let want = matches!(comp.comparison, Comparison::Matches | Comparison::Glob);
            if want { Flag::Lowered } else { Flag::Raised }
        }
        CompiledCompareMatcher::TextSet(set) => {
            let EvalValue::Str(text) = &left_val else {
                return Ok(Flag::Lowered);
            };
            let hit = set.contains(text.0.as_ref());
            let want = comp.comparison == Comparison::In;
            if hit == want {
                Flag::Raised
            } else {
                Flag::Lowered
            }
        }
        CompiledCompareMatcher::NumberSet(set) => {
            let EvalValue::Num(num) = &left_val else {
                return Ok(Flag::Lowered);
            };
            let hit = set.contains(num);
            let want = comp.comparison == Comparison::In;
            if hit == want {
                Flag::Raised
            } else {
                Flag::Lowered
            }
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
                refs.push(CompareTextSlice(text.0.as_ref()));
            }
            let encoded = ops::encode_tuple(refs.as_slice());
            let hit = set.contains(encoded.0.as_ref());
            let want = comp.comparison == Comparison::In;
            if hit == want {
                Flag::Raised
            } else {
                Flag::Lowered
            }
        }
    };
    Ok(matched)
}

/// Evaluate one composite `JoinKey` over `rows` using reusable scratch stacks.
pub(super) fn eval_join_key(
    key_pairs: &[CompiledJoinKeyPair],
    side: KeySide,
    rows: &[BoundRow<'_>],
) -> Result<KeyOutcome, ExecError> {
    let mut cells = Vec::with_capacity(key_pairs.len());
    let mut scratch = EvalScratch {
        work: Vec::new(),
        vals: EvalValStack(Vec::new()),
    };
    for pair in key_pairs {
        let expr = match side {
            KeySide::Probe => &pair.probe_expr,
            KeySide::Build => &pair.build_expr,
        };
        let outcome = eval_step::eval_expr_with_scratch(expr, rows, &mut scratch)?;
        match outcome {
            EvalOutcome::Value(val) => cells.push(eval_frame::eval_value_to_key_cell(&val)?),
            EvalOutcome::Absent => return Ok(KeyOutcome::Absent),
        }
    }
    Ok(KeyOutcome::Ready(JoinKey(cells.into_boxed_slice())))
}
