//! Pure scalar comparison operators for `condition_eval`.

use super::super::schema::{EvalReject, Scalar};
use super::scalars;
use crate::direct_match::concepts::program_ir::schema::{CompiledTupleSet, ConditionRegex};
use crate::direct_match::concepts::vm_ir::schema::SourceBytes;
use crate::direct_match::schema::CompiledCondition;
use ryo_language::Flag;
use ryo_language::walk::concepts::syntax_stream::schema::{
    Compatibility, ExpressionKey, ExpressionKeyPair, FloatPrecision,
};
use ryo_plan::pattern_plan::types::{Comparison, MatchValue};
use std::cmp::Ordering;

/// Apply an ordering comparison operator to a computed `Ordering`.
#[inline]
const fn apply_ord(op: Comparison, ord: Ordering) -> Flag {
    let matched = match op {
        Comparison::Equal => matches!(ord, Ordering::Equal),
        Comparison::Unequal => !matches!(ord, Ordering::Equal),
        Comparison::Less => matches!(ord, Ordering::Less),
        Comparison::Greater => matches!(ord, Ordering::Greater),
        Comparison::AtMost => !matches!(ord, Ordering::Greater),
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

/// Compare two `ExpressionKey`s, treating structurally compatible keys as equal.
#[inline]
fn compare_expr_keys(lhs: &ExpressionKey, rhs: &ExpressionKey) -> Ordering {
    if Compatibility::from(ExpressionKeyPair {
        left: lhs,
        right: rhs,
    }) == Compatibility::Compatible
    {
        Ordering::Equal
    } else {
        lhs.cmp(rhs)
    }
}

/// Compare evaluated `lhs` and `rhs` scalars according to `cond.condition.comparison`.
pub(super) fn compare_scalars(
    cond: &CompiledCondition,
    lhs: Scalar<'_>,
    rhs: Scalar<'_>,
) -> Result<(), EvalReject> {
    match cond.condition.comparison {
        Comparison::Matches | Comparison::Excludes | Comparison::Glob | Comparison::NotGlob => {
            let (Scalar::Bytes(bytes), ConditionRegex::Pattern(pattern)) = (lhs, &cond.regex)
            else {
                return Err(EvalReject::Undefined);
            };
            let want = matches!(
                cond.condition.comparison,
                Comparison::Matches | Comparison::Glob
            );
            if (scalars::regex_is_match(pattern, SourceBytes(&bytes.0)) == Flag::Raised) == want {
                Ok(())
            } else {
                Err(EvalReject::Mismatch)
            }
        }
        Comparison::In | Comparison::NotIn => {
            let Scalar::Bytes(bytes) = lhs else {
                return Err(EvalReject::Undefined);
            };
            let want = cond.condition.comparison == Comparison::In;
            let hit = match (&cond.tuple_set, &cond.condition.right) {
                (CompiledTupleSet::Indexed(set), _) => set.contains(bytes.0.as_ref()),
                (CompiledTupleSet::None, MatchValue::ByteSet(values)) => values
                    .iter()
                    .any(|item| item.as_ref().as_bytes() == bytes.0.as_ref()),
                _ => return Err(EvalReject::Undefined),
            };
            if hit == want {
                Ok(())
            } else {
                Err(EvalReject::Mismatch)
            }
        }
        Comparison::StartsWith
        | Comparison::NotStartsWith
        | Comparison::EndsWith
        | Comparison::NotEndsWith => {
            let (Scalar::Bytes(left_bytes), Scalar::Bytes(right_bytes)) = (lhs, rhs) else {
                return Err(EvalReject::Undefined);
            };
            let hit = if matches!(
                cond.condition.comparison,
                Comparison::StartsWith | Comparison::NotStartsWith
            ) {
                left_bytes.0.starts_with(&right_bytes.0)
            } else {
                left_bytes.0.ends_with(&right_bytes.0)
            };
            if hit
                == matches!(
                    cond.condition.comparison,
                    Comparison::StartsWith | Comparison::EndsWith
                )
            {
                Ok(())
            } else {
                Err(EvalReject::Mismatch)
            }
        }
        cmp @ (Comparison::Equal
        | Comparison::Unequal
        | Comparison::Less
        | Comparison::AtMost
        | Comparison::Greater
        | Comparison::AtLeast) => {
            let ord = match (&lhs, &rhs) {
                (Scalar::Number(left_num), Scalar::Number(right_num)) => left_num.cmp(right_num),
                (Scalar::Bytes(left_bytes), Scalar::Bytes(right_bytes)) => {
                    left_bytes.0.as_ref().cmp(right_bytes.0.as_ref())
                }
                (Scalar::Expression(left_expr), Scalar::Expression(right_expr)) => {
                    compare_expr_keys(left_expr, right_expr)
                }
                (
                    Scalar::Float(_, FloatPrecision::Inferred(inferred)),
                    Scalar::Float(right_key, FloatPrecision::Single),
                ) => inferred.as_bytes().cmp(right_key.0),
                (
                    Scalar::Float(left_key, FloatPrecision::Single),
                    Scalar::Float(_, FloatPrecision::Inferred(inferred)),
                ) => left_key.0.cmp(inferred.as_bytes()),
                (Scalar::Float(left_key, _), Scalar::Float(right_key, _)) => {
                    left_key.cmp(right_key)
                }
                _ => lhs.cmp(&rhs),
            };
            if apply_ord(cmp, ord) == Flag::Raised {
                Ok(())
            } else {
                Err(EvalReject::Mismatch)
            }
        }
    }
}
