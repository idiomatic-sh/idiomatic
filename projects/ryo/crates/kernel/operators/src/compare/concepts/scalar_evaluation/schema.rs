//! Resolve evaluation scope, pattern cache slots and comparison results.
use crate::compare::schema::{
    DynamicPatternScope, DynamicPatternSlot, DynamicPatternState, ScalarCell,
};
use crate::compare::types::{AnswerBank, Comparator, DynamicPatternKey, Scalar};
use crate::operands::types::FileDomain;
use ryo_table::table::types::CellKind;
use std::cmp::Ordering;
use std::marker::PhantomData;

/// The narrowest input that supplies every column referenced by an expression.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum EvaluationScope {
    /// All columns, if any, equal the open file.
    File,
    /// At least one column requires a value from the current row.
    Row,
}

impl From<(&Scalar, FileDomain)> for EvaluationScope {
    fn from((term, domain): (&Scalar, FileDomain)) -> Self {
        let needs_row = |operand: &Scalar| Self::from((operand, domain)) == Self::Row;
        let row_required = match term {
            Scalar::Value(..) => false,
            Scalar::Column(_, _, kind) => {
                domain != FileDomain::SingleFileClean || *kind != CellKind::File
            }
            Scalar::Compare(_, left, right)
            | Scalar::And(left, right)
            | Scalar::Or(left, right) => needs_row(left) || needs_row(right),
            Scalar::Not(inner) | Scalar::Test(_, inner, _) | Scalar::MemberSet(inner, ..) => {
                needs_row(inner)
            }
            Scalar::Member(inner, items, _) => needs_row(inner) || items.iter().any(needs_row),
            Scalar::Call(_, items) | Scalar::RejectedPattern(_, _, items) => {
                items.iter().any(needs_row)
            }
        };
        if row_required { Self::Row } else { Self::File }
    }
}

impl From<(&AnswerBank, DynamicPatternKey)> for DynamicPatternSlot {
    fn from((answers, key): (&AnswerBank, DynamicPatternKey)) -> Self {
        let scope = if u32::from(key.symbol) < answers.base_count.0 {
            DynamicPatternScope::Base
        } else {
            DynamicPatternScope::Local
        };
        let present = match scope {
            DynamicPatternScope::Base => answers.dynamic_base.contains_key(&key),
            DynamicPatternScope::Local => answers.dynamic_local.contains_key(&key),
        };
        let state = if present {
            DynamicPatternState::Cached
        } else {
            DynamicPatternState::Missing
        };
        Self { key, scope, state }
    }
}

/// A comparison after cell ordering, with no ordering for an absent operand.
pub(super) struct OrderedComparison(pub(super) Comparator, pub(super) Option<Ordering>);

/// Crate-internal wrapper for a [`ScalarCell`] built from [`OrderedComparison`].
pub(super) struct OrderedScalar(pub(super) ScalarCell);

impl From<OrderedComparison> for OrderedScalar {
    fn from(OrderedComparison(op, ordering): OrderedComparison) -> Self {
        Self(ScalarCell::from(ordering.is_some_and(|order| match op {
            Comparator::Equal => order.is_eq(),
            Comparator::NotEqual => order.is_ne(),
            Comparator::Less => order.is_lt(),
            Comparator::LessOrEqual => order.is_le(),
            Comparator::Greater => order.is_gt(),
            Comparator::GreaterOrEqual => order.is_ge(),
        })))
    }
}

/// Retain the open readers and cache for all expressions on a scan.
pub(super) struct RowScan<'a, S, C, T> {
    /// Worker holding the file dictionary and scalar choices.
    pub(super) scan: &'a mut S,
    /// Source cursors in plan order.
    pub(super) columns: &'a [T],
    /// Shared predicate results for this worker.
    pub(super) answers: &'a mut AnswerBank,
    /// Element cursor type borrowed through `T: AsRef<[C]>`.
    pub(super) cursor: PhantomData<fn() -> C>,
}
