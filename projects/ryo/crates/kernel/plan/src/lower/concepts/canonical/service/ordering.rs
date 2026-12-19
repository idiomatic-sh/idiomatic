//! Deterministic predicate ordering for canonical normalization.
use crate::lower::concepts::canonical::types::ConstantRank;
use crate::lower::concepts::canonical::types::ExpressionRank;
use ryo_operators::compare::types::ConstantEntry;
use ryo_operators::compare::types::ExpressionColumn;
use ryo_operators::compare::types::PlanConstant;
use ryo_operators::compare::types::PlanExpression;
use ryo_operators::compare::types::PlanNumber;
use ryo_operators::compare::types::SourceAlias;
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
    ConstantRank::from(left)
        .cmp(&ConstantRank::from(right))
        .then_with(|| match (left, right) {
            (PlanConstant::Number(lhs), PlanConstant::Number(rhs)) => cmp_number(*lhs, *rhs),
            (PlanConstant::Text(lhs), PlanConstant::Text(rhs)) => lhs.as_ref().cmp(rhs.as_ref()),
            (PlanConstant::List(lhs), PlanConstant::List(rhs)) => lhs
                .iter()
                .zip(rhs.iter())
                .map(|(first, second)| cmp_constant(first, second))
                .find(|ord| *ord != Ordering::Equal)
                .unwrap_or_else(|| lhs.len().cmp(&rhs.len())),
            (PlanConstant::Map(lhs), PlanConstant::Map(rhs)) => lhs
                .iter()
                .zip(rhs.iter())
                .map(|(first, second)| cmp_const_entry(first, second))
                .find(|ord| *ord != Ordering::Equal)
                .unwrap_or_else(|| lhs.len().cmp(&rhs.len())),
            _ => Ordering::Equal,
        })
}

/// Compare expression lists by their first difference, then by length.
fn cmp_exprs(left: &[PlanExpression], right: &[PlanExpression]) -> Ordering {
    left.iter()
        .zip(right)
        .map(|(lhs, rhs)| cmp_expr(lhs, rhs))
        .find(|ord| *ord != Ordering::Equal)
        .unwrap_or_else(|| left.len().cmp(&right.len()))
}

/// Deterministic total ordering over [`PlanExpression`].
pub(super) fn cmp_expr(left: &PlanExpression, right: &PlanExpression) -> Ordering {
    ExpressionRank::from(left)
        .cmp(&ExpressionRank::from(right))
        .then_with(|| match (left, right) {
            (PlanExpression::Column(lhs), PlanExpression::Column(rhs)) => cmp_col(lhs, rhs),
            (PlanExpression::Literal(lhs), PlanExpression::Literal(rhs)) => cmp_constant(lhs, rhs),
            (PlanExpression::Number(lhs), PlanExpression::Number(rhs)) => cmp_number(*lhs, *rhs),
            (PlanExpression::List(lhs), PlanExpression::List(rhs)) => cmp_exprs(lhs, rhs),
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
                .then_with(|| cmp_exprs(&lhs.arguments, &rhs.arguments)),
            (PlanExpression::Not(lhs), PlanExpression::Not(rhs)) => cmp_expr(lhs, rhs),
            _ => Ordering::Equal,
        })
}
