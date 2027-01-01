//! Single-argument 1-to-1 frame transitions for iterative `CompareExpr` and `ComparePredicate` cloning.

use crate::compare_plan::types::{CompareDistinct, CompareExpr, ComparePredicate};
use crate::pattern_plan::types::Comparison;
use ryo_relations::description::types::WordText;

/// Unary string/integer transformation kind on `CompareExpr`.
#[derive(Clone, Copy)]
pub(in crate::compare_plan) enum PlanCompareUnaryOp {
    /// `CompareExpr::Lower`.
    Lower,
    /// `CompareExpr::CharLen`.
    CharLen,
    /// `CompareExpr::NaturalKey`.
    NaturalKey,
}

/// Unary string transformation carrying one owned `WordText` argument on `CompareExpr`.
#[derive(Clone, Copy)]
pub(in crate::compare_plan) enum PlanCompareUnaryWordOp {
    /// `CompareExpr::Capture`.
    Capture,
    /// `CompareExpr::StripPrefix`.
    StripPrefix,
    /// `CompareExpr::StripSuffix`.
    StripSuffix,
}

/// Binary operation kind on `CompareExpr`.
#[derive(Clone, Copy)]
pub(in crate::compare_plan) enum PlanCompareBinaryExprOp {
    /// `CompareExpr::Concat`.
    Concat,
    /// `CompareExpr::Add`.
    Add,
    /// `CompareExpr::Subtract`.
    Subtract,
}

/// Single-node expansion of `&CompareExpr` for iterative post-order cloning.
pub(in crate::compare_plan) enum PlanCompareExprStep<'a> {
    /// Leaf node cloned immediately.
    Leaf(CompareExpr),
    /// Tuple node whose items must be cloned before reassembly.
    Tuple(&'a [CompareExpr]),
    /// Unary node without an extra argument.
    Unary(PlanCompareUnaryOp, &'a CompareExpr),
    /// Unary node carrying one cloned `WordText` argument.
    UnaryWord(PlanCompareUnaryWordOp, WordText, &'a CompareExpr),
    /// Binary node whose left and right operands must be cloned before reassembly.
    Binary(PlanCompareBinaryExprOp, &'a CompareExpr, &'a CompareExpr),
}

impl<'a> From<&'a CompareExpr> for PlanCompareExprStep<'a> {
    fn from(node: &'a CompareExpr) -> Self {
        match node {
            CompareExpr::Column(col) => Self::Leaf(CompareExpr::Column(*col)),
            CompareExpr::Text(text) => Self::Leaf(CompareExpr::Text(text.clone())),
            CompareExpr::Number(num) => Self::Leaf(CompareExpr::Number(*num)),
            CompareExpr::TextSet(items) => {
                Self::Leaf(CompareExpr::TextSet(Vec::from(items.as_slice())))
            }
            CompareExpr::NumberSet(items) => {
                Self::Leaf(CompareExpr::NumberSet(Vec::from(items.as_slice())))
            }
            CompareExpr::TupleSet(rows) => Self::Leaf(CompareExpr::TupleSet(
                rows.iter().map(|row| Vec::from(row.as_slice())).collect(),
            )),
            CompareExpr::Tuple(items) => Self::Tuple(items.as_slice()),
            CompareExpr::Concat(lhs, rhs) => {
                Self::Binary(PlanCompareBinaryExprOp::Concat, lhs, rhs)
            }
            CompareExpr::Add(lhs, rhs) => Self::Binary(PlanCompareBinaryExprOp::Add, lhs, rhs),
            CompareExpr::Subtract(lhs, rhs) => {
                Self::Binary(PlanCompareBinaryExprOp::Subtract, lhs, rhs)
            }
            CompareExpr::Capture(inner, arg) => {
                Self::UnaryWord(PlanCompareUnaryWordOp::Capture, arg.clone(), inner)
            }
            CompareExpr::StripPrefix(inner, arg) => {
                Self::UnaryWord(PlanCompareUnaryWordOp::StripPrefix, arg.clone(), inner)
            }
            CompareExpr::StripSuffix(inner, arg) => {
                Self::UnaryWord(PlanCompareUnaryWordOp::StripSuffix, arg.clone(), inner)
            }
            CompareExpr::Lower(inner) => Self::Unary(PlanCompareUnaryOp::Lower, inner),
            CompareExpr::CharLen(inner) => Self::Unary(PlanCompareUnaryOp::CharLen, inner),
            CompareExpr::NaturalKey(inner) => Self::Unary(PlanCompareUnaryOp::NaturalKey, inner),
        }
    }
}

/// Boxed non-recursive header payload of `ComparePredicate::Count`.
pub(in crate::compare_plan) struct PlanCompareCountHeader(
    pub(in crate::compare_plan) WordText,
    pub(in crate::compare_plan) CompareDistinct,
    pub(in crate::compare_plan) Comparison,
    pub(in crate::compare_plan) CompareExpr,
);

/// Single-node expansion of `&ComparePredicate` for iterative post-order cloning.
pub(in crate::compare_plan) enum PlanComparePredStep<'a> {
    /// Leaf predicate cloned immediately.
    Leaf(ComparePredicate),
    /// Binary `And`.
    And(&'a ComparePredicate, &'a ComparePredicate),
    /// Binary `Or`.
    Or(&'a ComparePredicate, &'a ComparePredicate),
    /// Correlated `NotExists`.
    NotExists(WordText, &'a ComparePredicate),
    /// Correlated `Exists`.
    Exists(WordText, &'a ComparePredicate),
    /// Correlated `Count`.
    Count(Box<PlanCompareCountHeader>, &'a ComparePredicate),
}

impl<'a> From<&'a ComparePredicate> for PlanComparePredStep<'a> {
    fn from(node: &'a ComparePredicate) -> Self {
        match node {
            ComparePredicate::True => Self::Leaf(ComparePredicate::True),
            ComparePredicate::Compare(comp) => Self::Leaf(ComparePredicate::Compare(comp.clone())),
            ComparePredicate::Cyclic {
                edge_relation,
                src_column,
                dst_column,
                from_expr,
                to_expr,
            } => Self::Leaf(ComparePredicate::Cyclic {
                edge_relation: edge_relation.clone(),
                src_column: *src_column,
                dst_column: *dst_column,
                from_expr: from_expr.clone(),
                to_expr: to_expr.clone(),
            }),
            ComparePredicate::ReachableCount {
                edge_relation,
                src_column,
                dst_column,
                from_expr,
                comparison,
                rhs,
            } => Self::Leaf(ComparePredicate::ReachableCount {
                edge_relation: edge_relation.clone(),
                src_column: *src_column,
                dst_column: *dst_column,
                from_expr: from_expr.clone(),
                comparison: *comparison,
                rhs: rhs.clone(),
            }),
            ComparePredicate::And(lhs, rhs) => Self::And(lhs, rhs),
            ComparePredicate::Or(lhs, rhs) => Self::Or(lhs, rhs),
            ComparePredicate::NotExists {
                relation,
                predicate,
            } => Self::NotExists(relation.clone(), predicate),
            ComparePredicate::Exists {
                relation,
                predicate,
            } => Self::Exists(relation.clone(), predicate),
            ComparePredicate::Count {
                relation,
                distinct,
                predicate,
                comparison,
                rhs,
            } => Self::Count(
                Box::new(PlanCompareCountHeader(
                    relation.clone(),
                    *distinct,
                    *comparison,
                    rhs.clone(),
                )),
                predicate,
            ),
        }
    }
}
