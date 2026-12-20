//! Resolve evaluation scope, pattern cache slots and comparison results.
use crate::compare::schema::{
    CellOrder, DynamicPatternScope, DynamicPatternSlot, DynamicPatternState, MembershipHit,
    ScalarCell,
};
use crate::compare::types::{
    AnswerBank, Comparator, DynamicPatternKey, Scalar, SourceColumns, SymbolSet,
};
use crate::operands::types::FileDomain;
use ryo_symbols::intern::types::Dictionary;
use ryo_symbols::lookup::types::{TextBytes, TextCount, TextId};
use ryo_table::table::types::CellKind;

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
        let scope = if u64::from(u32::from(key.symbol)) < answers.base_count.0 {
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
pub(super) struct OrderedComparison(pub(super) Comparator, pub(super) CellOrder);

/// Crate-internal wrapper for a [`ScalarCell`] built from [`OrderedComparison`].
pub(super) struct OrderedScalar(pub(super) ScalarCell);

impl From<OrderedComparison> for OrderedScalar {
    fn from(OrderedComparison(op, ordering): OrderedComparison) -> Self {
        Self(ScalarCell::from(match ordering {
            CellOrder::Incomparable => false,
            CellOrder::Ordered(order) => match op {
                Comparator::Equal => order.is_eq(),
                Comparator::NotEqual => order.is_ne(),
                Comparator::Less => order.is_lt(),
                Comparator::LessOrEqual => order.is_le(),
                Comparator::Greater => order.is_gt(),
                Comparator::GreaterOrEqual => order.is_ge(),
            },
        }))
    }
}

/// Retain the open readers and cache for all expressions on a scan.
pub(super) struct RowScan<'a, S, C> {
    /// Worker holding the file dictionary and scalar choices.
    pub(super) scan: &'a mut S,
    /// Source cursors in plan order.
    pub(super) columns: &'a [SourceColumns<C>],
    /// Shared predicate results for this worker.
    pub(super) answers: &'a mut AnswerBank,
}

/// Whether two same-kind present cells are equal (handling duplicate empty reserved symbol words).
pub(super) struct EqualCells(pub(super) bool);

impl From<(&Dictionary, ScalarCell, ScalarCell)> for EqualCells {
    fn from((dictionary, left, right): (&Dictionary, ScalarCell, ScalarCell)) -> Self {
        if left.1 == right.1 {
            return Self(true);
        }
        if left.0 != CellKind::Symbol {
            return Self(false);
        }
        let count = u64::from(TextCount::from(dictionary));
        let equal = match (Option::<TextId>::from(left), Option::<TextId>::from(right)) {
            (Some(left_id), Some(right_id))
                if u64::from(u32::from(left_id)) < count
                    && u64::from(u32::from(right_id)) < count =>
            {
                <&[u8]>::from(TextBytes::from(&dictionary[left_id])).is_empty()
                    && <&[u8]>::from(TextBytes::from(&dictionary[right_id])).is_empty()
            }
            _ => false,
        };
        Self(equal)
    }
}

/// Whether a same-kind cell matches a [`SymbolSet`], including reserved empty symbol equivalents.
pub(super) struct SymbolSetMatch(pub(super) bool);

impl From<(&Dictionary, ScalarCell, &SymbolSet)> for SymbolSetMatch {
    fn from((dictionary, subject, set): (&Dictionary, ScalarCell, &SymbolSet)) -> Self {
        if MembershipHit::from((set, subject.1)) == MembershipHit::Present {
            return Self(true);
        }
        if subject.0 != CellKind::Symbol {
            return Self(false);
        }
        let count = u64::from(TextCount::from(dictionary));
        let hit = Option::<TextId>::from(subject).is_some_and(|subject_id| {
            u64::from(u32::from(subject_id)) < count
                && <&[u8]>::from(TextBytes::from(&dictionary[subject_id])).is_empty()
                && set.words.iter().any(|&word| {
                    u32::try_from(word.0).is_ok_and(|raw| {
                        u64::from(raw) < count
                            && <&[u8]>::from(TextBytes::from(&dictionary[TextId::from(raw)]))
                                .is_empty()
                    })
                })
        });
        Self(hit)
    }
}
