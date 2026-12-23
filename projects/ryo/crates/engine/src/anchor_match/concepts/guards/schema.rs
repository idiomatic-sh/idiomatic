//! Typed comparisons of two materialized operands.
use crate::anchor_match::schema::{GuardFailure, GuardValue};
use crate::pack_compile::schema::{Guard, GuardPattern};
use ryo_language::walk::concepts::syntax_stream::schema::{Compatibility, FloatPrecision};
use ryo_plan::pattern_plan::types::Comparison;
use std::cmp::Ordering;

/// Result of one typed comparison.
#[derive(Debug, PartialEq, Eq)]
pub(super) enum ComparisonResult {
    /// Both operands satisfy the relation.
    Satisfied,
    /// The relation is false.
    Unsatisfied,
}
impl TryFrom<(&Guard, GuardValue<'_>, GuardValue<'_>)> for ComparisonResult {
    type Error = GuardFailure;
    fn try_from(
        (guard, left, right): (&Guard, GuardValue<'_>, GuardValue<'_>),
    ) -> Result<Self, Self::Error> {
        let test = &guard.condition;
        let order = match (&left, &right) {
            (GuardValue::Expression(lhs), GuardValue::Expression(rhs))
                if Compatibility::from((*lhs, *rhs)) == Compatibility::Compatible =>
            {
                Ordering::Equal
            }
            (
                GuardValue::Float(_, FloatPrecision::Inferred(single)),
                GuardValue::Float(rhs, FloatPrecision::Single),
            ) => single.as_str().cmp(rhs),
            (
                GuardValue::Float(lhs, FloatPrecision::Single),
                GuardValue::Float(_, FloatPrecision::Inferred(single)),
            ) => (*lhs).cmp(single.as_str()),
            (GuardValue::Float(lhs, _), GuardValue::Float(rhs, _)) => lhs.cmp(rhs),
            _ => left.cmp(&right),
        };
        Ok(
            if match test.comparison {
                Comparison::Equal => order == Ordering::Equal,
                Comparison::Unequal => order != Ordering::Equal,
                Comparison::Less => order == Ordering::Less,
                Comparison::Greater => order == Ordering::Greater,
                Comparison::AtMost => order != Ordering::Greater,
                Comparison::AtLeast => order != Ordering::Less,
                Comparison::Matches | Comparison::Excludes => {
                    let GuardValue::Bytes(bytes) = left else {
                        return Err(GuardFailure::Undefined);
                    };
                    let GuardPattern::Regex(pattern) = &guard.pattern else {
                        return Err(GuardFailure::Undefined);
                    };
                    pattern.is_match(&bytes) == (test.comparison == Comparison::Matches)
                }
            } {
                Self::Satisfied
            } else {
                Self::Unsatisfied
            },
        )
    }
}
