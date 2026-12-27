//! Single-node zipper transition constructors for iterative `Clone` of `CompareExpr` and `ComparePredicate`.

use super::super::{CompareComparison, CompareDistinct, CompareExpr, ComparePredicate};
use crate::pattern_plan::types::Comparison;
use ryo_ryoql::query_tokens::types::WordText;
use std::slice;

/// Unary string/integer transformation kind on `CompareExpr`.
#[derive(Clone, Copy)]
pub(super) enum UnaryExprOp {
    /// `CompareExpr::Lower`.
    Lower,
    /// `CompareExpr::CharLen`.
    CharLen,
    /// `CompareExpr::NaturalKey`.
    NaturalKey,
}

/// Unary string transformation carrying one owned `WordText` argument on `CompareExpr`.
#[derive(Clone, Copy)]
pub(super) enum UnaryWordExprOp {
    /// `CompareExpr::Capture`.
    Capture,
    /// `CompareExpr::StripPrefix`.
    StripPrefix,
    /// `CompareExpr::StripSuffix`.
    StripSuffix,
}

/// Binary operation kind on `CompareExpr`.
#[derive(Clone, Copy)]
pub(super) enum BinaryExprOp {
    /// `CompareExpr::Concat`.
    Concat,
    /// `CompareExpr::Add`.
    Add,
    /// `CompareExpr::Subtract`.
    Subtract,
}

/// Typed zipper parent frame for iterative `CompareExpr::clone`.
pub(super) enum ExprParentFrame<'a> {
    /// Cloning elements of `CompareExpr::Tuple`.
    Tuple {
        /// Already-cloned leading elements.
        out: Vec<CompareExpr>,
        /// Remaining elements after the active child.
        rest: slice::Iter<'a, CompareExpr>,
    },
    /// Cloning the inner operand of a unary `CompareExpr`.
    Unary(UnaryExprOp),
    /// Cloning the inner operand of a unary `CompareExpr` carrying a `WordText`.
    UnaryWord(UnaryWordExprOp, WordText),
    /// Cloning the left operand of a binary `CompareExpr`.
    BinaryLhs {
        /// Binary operator kind.
        op: BinaryExprOp,
        /// Right operand awaiting cloning.
        rhs: &'a CompareExpr,
    },
    /// Cloning the right operand of a binary `CompareExpr`.
    BinaryRhs {
        /// Binary operator kind.
        op: BinaryExprOp,
        /// Already-cloned left operand.
        lhs: Box<CompareExpr>,
    },
}

/// Outcome of entering or attaching a `CompareExpr` node in the typed zipper.
pub(super) enum ExprStep<'a> {
    /// Completed node clone.
    Done(CompareExpr),
    /// Descend into `child` after pushing `parent`.
    Descend {
        /// Suspended parent frame awaiting `child`'s clone.
        parent: ExprParentFrame<'a>,
        /// Child expression to clone next.
        child: &'a CompareExpr,
    },
}

/// Enter `expr`, cloning leaves directly or returning the first child descent frame.
pub(super) fn enter_compare_expr(expr: &CompareExpr) -> ExprStep<'_> {
    match expr {
        CompareExpr::Column(col) => ExprStep::Done(CompareExpr::Column(*col)),
        CompareExpr::Text(word) => ExprStep::Done(CompareExpr::Text(word.clone())),
        CompareExpr::Number(num) => ExprStep::Done(CompareExpr::Number(*num)),
        CompareExpr::TextSet(items) => {
            ExprStep::Done(CompareExpr::TextSet(Vec::from(items.as_slice())))
        }
        CompareExpr::NumberSet(items) => {
            ExprStep::Done(CompareExpr::NumberSet(Vec::from(items.as_slice())))
        }
        CompareExpr::TupleSet(rows) => ExprStep::Done(CompareExpr::TupleSet(
            rows.iter().map(|row| Vec::from(row.as_slice())).collect(),
        )),
        CompareExpr::Tuple(items) => {
            let mut rest = items.iter();
            match rest.next() {
                Some(first) => ExprStep::Descend {
                    parent: ExprParentFrame::Tuple {
                        out: Vec::with_capacity(items.len()),
                        rest,
                    },
                    child: first,
                },
                None => ExprStep::Done(CompareExpr::Tuple(Vec::new())),
            }
        }
        CompareExpr::Concat(lhs, rhs) => ExprStep::Descend {
            parent: ExprParentFrame::BinaryLhs {
                op: BinaryExprOp::Concat,
                rhs,
            },
            child: lhs,
        },
        CompareExpr::Add(lhs, rhs) => ExprStep::Descend {
            parent: ExprParentFrame::BinaryLhs {
                op: BinaryExprOp::Add,
                rhs,
            },
            child: lhs,
        },
        CompareExpr::Subtract(lhs, rhs) => ExprStep::Descend {
            parent: ExprParentFrame::BinaryLhs {
                op: BinaryExprOp::Subtract,
                rhs,
            },
            child: lhs,
        },
        CompareExpr::Capture(inner, pattern) => ExprStep::Descend {
            parent: ExprParentFrame::UnaryWord(UnaryWordExprOp::Capture, pattern.clone()),
            child: inner,
        },
        CompareExpr::StripPrefix(inner, prefix) => ExprStep::Descend {
            parent: ExprParentFrame::UnaryWord(UnaryWordExprOp::StripPrefix, prefix.clone()),
            child: inner,
        },
        CompareExpr::StripSuffix(inner, suffix) => ExprStep::Descend {
            parent: ExprParentFrame::UnaryWord(UnaryWordExprOp::StripSuffix, suffix.clone()),
            child: inner,
        },
        CompareExpr::Lower(inner) => ExprStep::Descend {
            parent: ExprParentFrame::Unary(UnaryExprOp::Lower),
            child: inner,
        },
        CompareExpr::CharLen(inner) => ExprStep::Descend {
            parent: ExprParentFrame::Unary(UnaryExprOp::CharLen),
            child: inner,
        },
        CompareExpr::NaturalKey(inner) => ExprStep::Descend {
            parent: ExprParentFrame::Unary(UnaryExprOp::NaturalKey),
            child: inner,
        },
    }
}

/// Attach a completed child `built` into `parent` and descend into the next sibling or finish.
pub(super) fn attach_compare_expr(parent: ExprParentFrame<'_>, built: CompareExpr) -> ExprStep<'_> {
    match parent {
        ExprParentFrame::Tuple { mut out, mut rest } => {
            out.push(built);
            match rest.next() {
                Some(next) => ExprStep::Descend {
                    parent: ExprParentFrame::Tuple { out, rest },
                    child: next,
                },
                None => ExprStep::Done(CompareExpr::Tuple(out)),
            }
        }
        ExprParentFrame::Unary(op) => ExprStep::Done(match op {
            UnaryExprOp::Lower => CompareExpr::Lower(Box::new(built)),
            UnaryExprOp::CharLen => CompareExpr::CharLen(Box::new(built)),
            UnaryExprOp::NaturalKey => CompareExpr::NaturalKey(Box::new(built)),
        }),
        ExprParentFrame::UnaryWord(op, word) => ExprStep::Done(match op {
            UnaryWordExprOp::Capture => CompareExpr::Capture(Box::new(built), word),
            UnaryWordExprOp::StripPrefix => CompareExpr::StripPrefix(Box::new(built), word),
            UnaryWordExprOp::StripSuffix => CompareExpr::StripSuffix(Box::new(built), word),
        }),
        ExprParentFrame::BinaryLhs { op, rhs } => ExprStep::Descend {
            parent: ExprParentFrame::BinaryRhs {
                op,
                lhs: Box::new(built),
            },
            child: rhs,
        },
        ExprParentFrame::BinaryRhs { op, lhs } => ExprStep::Done(match op {
            BinaryExprOp::Concat => CompareExpr::Concat(lhs, Box::new(built)),
            BinaryExprOp::Add => CompareExpr::Add(lhs, Box::new(built)),
            BinaryExprOp::Subtract => CompareExpr::Subtract(lhs, Box::new(built)),
        }),
    }
}

/// Binary logical connective kind for `ComparePredicate`.
#[derive(Clone, Copy)]
pub(super) enum BinaryPredOp {
    /// `ComparePredicate::And`.
    And,
    /// `ComparePredicate::Or`.
    Or,
}

/// Boxed non-recursive header of `ComparePredicate::Count`.
pub(super) struct CountHeader {
    /// Target relation name.
    relation: WordText,
    /// Distinct-column selector.
    distinct: CompareDistinct,
    /// Comparison operator.
    comparison: Comparison,
    /// Cloned right-hand expression.
    rhs: CompareExpr,
}

/// Typed zipper parent frame for iterative `ComparePredicate::clone`.
pub(super) enum PredParentFrame<'a> {
    /// Cloning left operand of `And` / `Or`.
    BinaryLhs {
        /// Logical connective.
        op: BinaryPredOp,
        /// Right operand awaiting cloning.
        rhs: &'a ComparePredicate,
    },
    /// Cloning right operand of `And` / `Or`.
    BinaryRhs {
        /// Logical connective.
        op: BinaryPredOp,
        /// Already-cloned left operand.
        lhs: Box<ComparePredicate>,
    },
    /// Cloning child predicate of `NotExists`.
    NotExists(WordText),
    /// Cloning child predicate of `Exists`.
    Exists(WordText),
    /// Cloning child predicate of `Count`.
    Count(Box<CountHeader>),
}

/// Outcome of entering or attaching a `ComparePredicate` node in the typed zipper.
pub(super) enum PredStep<'a> {
    /// Completed predicate clone.
    Done(ComparePredicate),
    /// Descend into `child` after pushing `parent`.
    Descend {
        /// Suspended parent frame awaiting `child`'s clone.
        parent: PredParentFrame<'a>,
        /// Child predicate to clone next.
        child: &'a ComparePredicate,
    },
}

/// Enter `pred`, cloning leaves directly or returning the first child descent frame.
pub(super) fn enter_compare_pred(pred: &ComparePredicate) -> PredStep<'_> {
    match pred {
        ComparePredicate::True => PredStep::Done(ComparePredicate::True),
        ComparePredicate::Compare(CompareComparison {
            left,
            comparison,
            right,
        }) => PredStep::Done(ComparePredicate::Compare(CompareComparison {
            left: left.clone(),
            comparison: *comparison,
            right: right.clone(),
        })),
        ComparePredicate::Cyclic {
            edge_relation,
            src_column,
            dst_column,
            from_expr,
            to_expr,
        } => PredStep::Done(ComparePredicate::Cyclic {
            edge_relation: edge_relation.clone(),
            src_column: *src_column,
            dst_column: *dst_column,
            from_expr: from_expr.clone(),
            to_expr: to_expr.clone(),
        }),
        ComparePredicate::And(lhs, rhs) => PredStep::Descend {
            parent: PredParentFrame::BinaryLhs {
                op: BinaryPredOp::And,
                rhs,
            },
            child: lhs,
        },
        ComparePredicate::Or(lhs, rhs) => PredStep::Descend {
            parent: PredParentFrame::BinaryLhs {
                op: BinaryPredOp::Or,
                rhs,
            },
            child: lhs,
        },
        ComparePredicate::NotExists {
            relation,
            predicate,
        } => PredStep::Descend {
            parent: PredParentFrame::NotExists(relation.clone()),
            child: predicate,
        },
        ComparePredicate::Exists {
            relation,
            predicate,
        } => PredStep::Descend {
            parent: PredParentFrame::Exists(relation.clone()),
            child: predicate,
        },
        ComparePredicate::Count {
            relation,
            distinct,
            predicate,
            comparison,
            rhs,
        } => PredStep::Descend {
            parent: PredParentFrame::Count(Box::new(CountHeader {
                relation: relation.clone(),
                distinct: *distinct,
                comparison: *comparison,
                rhs: rhs.clone(),
            })),
            child: predicate,
        },
    }
}

/// Attach a completed child `built` into `parent` and descend into the right operand or finish.
pub(super) fn attach_compare_pred(
    parent: PredParentFrame<'_>,
    built: ComparePredicate,
) -> PredStep<'_> {
    match parent {
        PredParentFrame::BinaryLhs { op, rhs } => PredStep::Descend {
            parent: PredParentFrame::BinaryRhs {
                op,
                lhs: Box::new(built),
            },
            child: rhs,
        },
        PredParentFrame::BinaryRhs { op, lhs } => PredStep::Done(match op {
            BinaryPredOp::And => ComparePredicate::And(lhs, Box::new(built)),
            BinaryPredOp::Or => ComparePredicate::Or(lhs, Box::new(built)),
        }),
        PredParentFrame::NotExists(relation) => PredStep::Done(ComparePredicate::NotExists {
            relation,
            predicate: Box::new(built),
        }),
        PredParentFrame::Exists(relation) => PredStep::Done(ComparePredicate::Exists {
            relation,
            predicate: Box::new(built),
        }),
        PredParentFrame::Count(header) => PredStep::Done(ComparePredicate::Count {
            relation: header.relation,
            distinct: header.distinct,
            predicate: Box::new(built),
            comparison: header.comparison,
            rhs: header.rhs,
        }),
    }
}
