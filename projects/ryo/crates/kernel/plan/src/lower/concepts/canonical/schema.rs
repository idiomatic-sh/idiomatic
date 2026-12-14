//! Structural ordering for canonical expressions, nested constants and argument lists.

use super::types::ExprRank;
use ryo_operators::{
    ConstantEntry, ExpressionColumn, PlanConstant, PlanExpression, PlanNumber, SourceAlias,
};
use std::cmp::Ordering;

/// Deterministic total ordering over [`SourceAlias`].
fn cmp_alias(left: &SourceAlias, right: &SourceAlias) -> Ordering {
    match (left, right) {
        (SourceAlias::Unwritten, SourceAlias::Unwritten) => Ordering::Equal,
        (SourceAlias::Unwritten, SourceAlias::Written(_)) => Ordering::Less,
        (SourceAlias::Written(_), SourceAlias::Unwritten) => Ordering::Greater,
        (SourceAlias::Written(lhs), SourceAlias::Written(rhs)) => lhs.as_ref().cmp(rhs.as_ref()),
    }
}

/// Deterministic total ordering over [`ExpressionColumn`].
fn cmp_col(left: &ExpressionColumn, right: &ExpressionColumn) -> Ordering {
    cmp_alias(&left.alias, &right.alias)
        .then_with(|| left.column.as_ref().cmp(right.column.as_ref()))
}

/// Deterministic total ordering over [`PlanNumber`].
fn cmp_number(left: PlanNumber, right: PlanNumber) -> Ordering {
    match (left, right) {
        (PlanNumber::Whole(lhs), PlanNumber::Whole(rhs)) => lhs.cmp(&rhs),
        (PlanNumber::Whole(_), PlanNumber::Fraction(_)) => Ordering::Less,
        (PlanNumber::Fraction(_), PlanNumber::Whole(_)) => Ordering::Greater,
        (PlanNumber::Fraction(lhs), PlanNumber::Fraction(rhs)) => lhs.cmp(&rhs),
    }
}

/// Deterministic total ordering over [`ConstantEntry`].
fn cmp_const_entry(left: &ConstantEntry, right: &ConstantEntry) -> Ordering {
    left.key
        .as_ref()
        .cmp(right.key.as_ref())
        .then_with(|| cmp_constant(&left.value, &right.value))
}

/// Deterministic total ordering over [`PlanConstant`].
fn cmp_constant(left: &PlanConstant, right: &PlanConstant) -> Ordering {
    let rank = |constant: &PlanConstant| match constant {
        PlanConstant::Absent => 0_u8,
        PlanConstant::Number(_) => 1_u8,
        PlanConstant::Text(_) => 2_u8,
        PlanConstant::List(_) => 3_u8,
        PlanConstant::Map(_) => 4_u8,
    };
    rank(left)
        .cmp(&rank(right))
        .then_with(|| match (left, right) {
            (PlanConstant::Number(lhs), PlanConstant::Number(rhs)) => cmp_number(*lhs, *rhs),
            (PlanConstant::Text(lhs), PlanConstant::Text(rhs)) => lhs.as_ref().cmp(rhs.as_ref()),
            (PlanConstant::List(lhs), PlanConstant::List(rhs)) => cmp_slice(lhs, rhs),
            (PlanConstant::Map(lhs), PlanConstant::Map(rhs)) => cmp_slice(lhs, rhs),
            _ => Ordering::Equal,
        })
}

/// Ordering used inside constant lists, map entries and expression lists.
pub(super) trait CanonicalOrder {
    /// Compare values by the canonical expression ordering.
    fn compare(&self, other: &Self) -> Ordering;
}

impl CanonicalOrder for PlanConstant {
    fn compare(&self, other: &Self) -> Ordering {
        cmp_constant(self, other)
    }
}

impl CanonicalOrder for ConstantEntry {
    fn compare(&self, other: &Self) -> Ordering {
        cmp_const_entry(self, other)
    }
}

impl CanonicalOrder for PlanExpression {
    fn compare(&self, other: &Self) -> Ordering {
        cmp_expr(self, other)
    }
}

/// Compare common prefixes before breaking ties by length.
fn cmp_slice<T>(left: &[T], right: &[T]) -> Ordering
where
    T: CanonicalOrder,
{
    left.iter()
        .zip(right)
        .map(|(lhs, rhs)| lhs.compare(rhs))
        .find(|ord| *ord != Ordering::Equal)
        .unwrap_or_else(|| left.len().cmp(&right.len()))
}

/// Variant rank for [`PlanExpression`].
fn expr_rank(expr: &PlanExpression) -> ExprRank {
    ExprRank(match expr {
        PlanExpression::Column(_) => 0_u8,
        PlanExpression::Literal(_) => 1_u8,
        PlanExpression::Number(_) => 2_u8,
        PlanExpression::List(_) => 3_u8,
        PlanExpression::Compare(_) => 4_u8,
        PlanExpression::In(_) => 5_u8,
        PlanExpression::NotIn(_) => 6_u8,
        PlanExpression::Call(_) => 7_u8,
        PlanExpression::Not(_) => 8_u8,
        PlanExpression::And(_) => 9_u8,
        PlanExpression::Or(_) => 10_u8,
    })
}

/// Deterministic total ordering over [`PlanExpression`].
fn cmp_expr(left: &PlanExpression, right: &PlanExpression) -> Ordering {
    expr_rank(left)
        .cmp(&expr_rank(right))
        .then_with(|| match (left, right) {
            (PlanExpression::Column(lhs), PlanExpression::Column(rhs)) => cmp_col(lhs, rhs),
            (PlanExpression::Literal(lhs), PlanExpression::Literal(rhs)) => cmp_constant(lhs, rhs),
            (PlanExpression::Number(lhs), PlanExpression::Number(rhs)) => cmp_number(*lhs, *rhs),
            (PlanExpression::List(lhs), PlanExpression::List(rhs)) => cmp_slice(lhs, rhs),
            (PlanExpression::Compare(lhs), PlanExpression::Compare(rhs)) => lhs
                .comparator
                .cmp(&rhs.comparator)
                .then_with(|| cmp_expr(&lhs.left, &rhs.left))
                .then_with(|| cmp_expr(&lhs.right, &rhs.right)),
            (PlanExpression::In(lhs), PlanExpression::In(rhs))
            | (PlanExpression::NotIn(lhs), PlanExpression::NotIn(rhs))
            | (PlanExpression::And(lhs), PlanExpression::And(rhs))
            | (PlanExpression::Or(lhs), PlanExpression::Or(rhs)) => {
                cmp_expr(&lhs.left, &rhs.left).then_with(|| cmp_expr(&lhs.right, &rhs.right))
            }
            (PlanExpression::Call(lhs), PlanExpression::Call(rhs)) => lhs
                .function
                .cmp(&rhs.function)
                .then_with(|| cmp_slice(&lhs.arguments, &rhs.arguments)),
            (PlanExpression::Not(lhs), PlanExpression::Not(rhs)) => cmp_expr(lhs, rhs),
            _ => Ordering::Equal,
        })
}
