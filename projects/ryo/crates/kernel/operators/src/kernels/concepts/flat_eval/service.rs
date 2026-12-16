//! Compile flattened `Scalar` predicates and projections into tight zero-recursion inner loops.
use super::interface::{FlatColumnsServicePort, FlatEvalServicePort};
use super::schema::{FlatCheck, FlatCol, FlatProj, FlatVerdict};
use crate::compare::schema::MembershipHit;
use crate::compare::schema::ScalarCell;
use crate::compare::types::{Comparator, Membership, PredicateOutcome, Scalar, WholeNumber};
use crate::operator_catalog::concepts::observation::interface::ObservationServicePort;
use crate::operator_catalog::errors::OperatorFault;
use crate::steps::types::SourceOrdinal;
use instrumentation::{Instruments as _, MeasurementCount};
use ryo_table::column_read::interface::ColumnReadServicePort as ColumnRead;
use ryo_table::table::schema::ColumnNumber;
use ryo_table::table::types::{CellKind, CellWord, DirectSlice, RowNumber};
use std::cmp::Ordering;

/// Reverse an ordering comparator when swapping its operands.
const fn flip_op(op: Comparator) -> Comparator {
    match op {
        Comparator::Less => Comparator::Greater,
        Comparator::LessOrEqual => Comparator::GreaterOrEqual,
        Comparator::Greater => Comparator::Less,
        Comparator::GreaterOrEqual => Comparator::LessOrEqual,
        Comparator::Equal => Comparator::Equal,
        Comparator::NotEqual => Comparator::NotEqual,
    }
}

/// Apply an ordering comparator to a `std::cmp::Ordering`.
#[inline]
const fn ord_verdict(op: Comparator, ord: Ordering) -> FlatVerdict {
    let holds = match op {
        Comparator::Less => ord.is_lt(),
        Comparator::LessOrEqual => ord.is_le(),
        Comparator::Greater => ord.is_gt(),
        Comparator::GreaterOrEqual => ord.is_ge(),
        Comparator::Equal => ord.is_eq(),
        Comparator::NotEqual => ord.is_ne(),
    };
    if holds {
        FlatVerdict::Holds
    } else {
        FlatVerdict::Fails
    }
}

impl<C: ColumnRead> ColumnRead for FlatCol<'_, C> {
    #[inline]
    fn at(&self, row: RowNumber) -> CellWord {
        match self {
            Self::Slice(slice) => {
                let idx = usize::try_from(u32::from(row)).unwrap_or(usize::MAX);
                slice.get(idx).copied().unwrap_or_else(|| u64::MAX.into())
            }
            Self::Cursor(cursor) => cursor.at(row),
        }
    }
    fn direct_slice(&self) -> DirectSlice<'_> {
        match self {
            Self::Slice(slice) => DirectSlice::Contiguous(slice),
            Self::Cursor(cursor) => cursor.direct_slice(),
        }
    }
}

impl<C: ColumnRead> FlatColumnsServicePort<C> for [Vec<C>] {
    /// Resolve a pre-bound column accessor from `columns[source][col]`, hoisting contiguous slices.
    fn cursor(&self, source: SourceOrdinal, col: ColumnNumber) -> Option<FlatCol<'_, C>> {
        let Ok(col_idx) = usize::try_from(u32::from(col)) else {
            return None;
        };
        let bound = self.get(usize::from(source))?.get(col_idx)?;
        Some(match bound.direct_slice() {
            DirectSlice::Contiguous(slice) => FlatCol::Slice(slice),
            DirectSlice::Translated => FlatCol::Cursor(bound),
        })
    }

    /// Compile a same-kind column-to-column comparison into a `FlatCheck`, if eligible.
    fn compile_col_col<'a>(
        &'a self,
        op: Comparator,
        left: &'a Scalar,
        right: &'a Scalar,
    ) -> Option<FlatCheck<'a, C>> {
        let (Scalar::Column(ls, lc, lk), Scalar::Column(rs, rc, rk)) = (left, right) else {
            return None;
        };
        if lk != rk {
            return None;
        }
        let (left_col, right_col) = (self.cursor(*ls, *lc)?, self.cursor(*rs, *rc)?);
        match op {
            Comparator::Equal => Some(FlatCheck::EqCC {
                left_src: *ls,
                left_col,
                right_src: *rs,
                right_col,
            }),
            Comparator::NotEqual => Some(FlatCheck::NeCC {
                left_src: *ls,
                left_col,
                right_src: *rs,
                right_col,
            }),
            Comparator::Less
            | Comparator::LessOrEqual
            | Comparator::Greater
            | Comparator::GreaterOrEqual => match lk {
                CellKind::Number => Some(FlatCheck::SignedCC {
                    op,
                    left_src: *ls,
                    left_col,
                    right_src: *rs,
                    right_col,
                }),
                CellKind::Node | CellKind::Span => Some(FlatCheck::UnsignedCC {
                    op,
                    left_src: *ls,
                    left_col,
                    right_src: *rs,
                    right_col,
                }),
                CellKind::Symbol | CellKind::File | CellKind::Flag => None,
            },
        }
    }

    /// Compile a same-kind column-to-constant comparison into a `FlatCheck`, if eligible.
    fn compile_col_val<'a>(
        &'a self,
        op: Comparator,
        left: &'a Scalar,
        right: &'a Scalar,
    ) -> Option<FlatCheck<'a, C>> {
        for (col_side, val_side, norm_op) in [(left, right, op), (right, left, flip_op(op))] {
            let (Scalar::Column(src, col, ck), Scalar::Value(vk, val)) = (col_side, val_side)
            else {
                continue;
            };
            if ck != vk || u64::from(*val) == u64::MAX {
                continue;
            }
            let Some(bound_col) = self.cursor(*src, *col) else {
                continue;
            };
            match norm_op {
                Comparator::Equal
                    if matches!(
                        ck,
                        CellKind::Symbol
                            | CellKind::Number
                            | CellKind::Node
                            | CellKind::Span
                            | CellKind::Flag
                    ) =>
                {
                    return Some(FlatCheck::EqCK {
                        src: *src,
                        col: bound_col,
                        val: *val,
                    });
                }
                Comparator::NotEqual
                    if matches!(
                        ck,
                        CellKind::Symbol
                            | CellKind::Number
                            | CellKind::Node
                            | CellKind::Span
                            | CellKind::Flag
                    ) =>
                {
                    return Some(FlatCheck::NeCK {
                        src: *src,
                        col: bound_col,
                        val: *val,
                    });
                }
                Comparator::Less
                | Comparator::LessOrEqual
                | Comparator::Greater
                | Comparator::GreaterOrEqual => match ck {
                    CellKind::Number => {
                        return Some(FlatCheck::SignedCK {
                            op: norm_op,
                            src: *src,
                            col: bound_col,
                            val: WholeNumber::from(u64::from(*val).cast_signed()),
                        });
                    }
                    CellKind::Node | CellKind::Span => {
                        return Some(FlatCheck::UnsignedCK {
                            op: norm_op,
                            src: *src,
                            col: bound_col,
                            val: *val,
                        });
                    }
                    CellKind::Symbol | CellKind::File | CellKind::Flag => {}
                },
                Comparator::Equal | Comparator::NotEqual => {}
            }
        }
        None
    }

    /// Compile one comparison `Scalar::Compare(op, left, right)` into a `FlatCheck`.
    fn compile_compare<'a>(
        &'a self,
        op: Comparator,
        left: &'a Scalar,
        right: &'a Scalar,
        original: &'a Scalar,
    ) -> FlatCheck<'a, C> {
        self.compile_col_col(op, left, right)
            .or_else(|| self.compile_col_val(op, left, right))
            .unwrap_or(FlatCheck::Fallback(original))
    }

    /// Compile a slice of flattened `Scalar` conjuncts into a `Vec<FlatCheck>`, eliding constant true terms.
    fn compile_checks<'a>(&'a self, preds: &[&'a Scalar]) -> Vec<FlatCheck<'a, C>> {
        let mut out = Vec::with_capacity(preds.len());
        for &pred in preds {
            match pred {
                Scalar::Value(kind, word) => {
                    if PredicateOutcome::from(ScalarCell(*kind, *word)) != PredicateOutcome::Holds {
                        out.push(FlatCheck::AlwaysFails);
                    }
                }
                Scalar::Compare(op, left, right) => {
                    out.push(self.compile_compare(*op, left, right, pred));
                }
                Scalar::MemberSet(left, vk, set, membership) => {
                    if let Scalar::Column(src, col, ck) = left.as_ref()
                        && ck == vk
                        && let Some(bound_col) = self.cursor(*src, *col)
                    {
                        out.push(match membership {
                            Membership::Inside => FlatCheck::InSet {
                                src: *src,
                                col: bound_col,
                                set,
                            },
                            Membership::Outside => FlatCheck::NotInSet {
                                src: *src,
                                col: bound_col,
                                set,
                            },
                            Membership::OutsidePresent => FlatCheck::NotEqSet {
                                src: *src,
                                col: bound_col,
                                set,
                            },
                        });
                    } else {
                        out.push(FlatCheck::Fallback(pred));
                    }
                }
                Scalar::Column(..)
                | Scalar::And(..)
                | Scalar::Or(..)
                | Scalar::Not(_)
                | Scalar::Member(..)
                | Scalar::Test(..)
                | Scalar::RejectedPattern(..)
                | Scalar::Call(..) => out.push(FlatCheck::Fallback(pred)),
            }
        }
        out
    }
}

impl<Owner: ObservationServicePort> FlatEvalServicePort for Owner {
    fn compile_projections<'a, C>(
        &self,
        values: &'a [Scalar],
        columns: &'a [Vec<C>],
    ) -> Vec<FlatProj<'a, C>>
    where
        C: ColumnRead,
    {
        let kit = self.operation_observer();
        let point = concat!(module_path!(), stringify!(::compile_projections)).into();
        let start = kit.enter(point);
        let mut out = Vec::with_capacity(values.len());
        for expr in values {
            match expr {
                Scalar::Column(src, col, _) => {
                    if let Some(bound_col) = columns.cursor(*src, *col) {
                        out.push(FlatProj::Column {
                            src: *src,
                            col: bound_col,
                        });
                    } else {
                        out.push(FlatProj::Fallback(expr));
                    }
                }
                Scalar::Value(_, word) => out.push(FlatProj::Value(*word)),
                Scalar::Compare(..)
                | Scalar::And(..)
                | Scalar::Or(..)
                | Scalar::Not(_)
                | Scalar::Member(..)
                | Scalar::MemberSet(..)
                | Scalar::Test(..)
                | Scalar::RejectedPattern(..)
                | Scalar::Call(..) => out.push(FlatProj::Fallback(expr)),
            }
        }
        kit.leave(
            start,
            &[MeasurementCount {
                name: stringify!(columns).into(),
                value: u64::try_from(out.len()).unwrap_or(u64::MAX).into(),
            }],
        );
        out
    }
}

/// Read the row number for `src` from `rows`.
#[inline]
fn row_at(rows: &[RowNumber], src: SourceOrdinal) -> Result<RowNumber, OperatorFault> {
    let Some(&row) = rows.get(usize::from(src)) else {
        return Err(OperatorFault::MissingInput);
    };
    Ok(row)
}

/// Evaluate all compiled `FlatCheck`s against `rows`, short-circuiting on the first failure.
#[inline]
pub(crate) fn eval_checks<C>(
    checks: &[FlatCheck<'_, C>],
    rows: &[RowNumber],
    eval: &mut impl FnMut(&Scalar, &[RowNumber]) -> Result<ScalarCell, OperatorFault>,
) -> Result<FlatVerdict, OperatorFault>
where
    C: ColumnRead,
{
    for check in checks {
        let holds = match check {
            FlatCheck::EqCC {
                left_src,
                left_col,
                right_src,
                right_col,
            } => {
                let lv = u64::from(left_col.at(row_at(rows, *left_src)?));
                let rv = u64::from(right_col.at(row_at(rows, *right_src)?));
                lv != u64::MAX && lv == rv
            }
            FlatCheck::NeCC {
                left_src,
                left_col,
                right_src,
                right_col,
            } => {
                let lv = u64::from(left_col.at(row_at(rows, *left_src)?));
                let rv = u64::from(right_col.at(row_at(rows, *right_src)?));
                lv != rv || lv == u64::MAX
            }
            FlatCheck::EqCK { src, col, val } => col.at(row_at(rows, *src)?) == *val,
            FlatCheck::NeCK { src, col, val } => {
                let w = col.at(row_at(rows, *src)?);
                u64::from(w) != u64::MAX && w != *val
            }
            FlatCheck::InSet { src, col, set } => {
                let w = col.at(row_at(rows, *src)?);
                u64::from(w) != u64::MAX && MembershipHit::from((*set, w)) == MembershipHit::Present
            }
            FlatCheck::NotInSet { src, col, set } => {
                let w = col.at(row_at(rows, *src)?);
                u64::from(w) == u64::MAX || MembershipHit::from((*set, w)) == MembershipHit::Absent
            }
            FlatCheck::NotEqSet { src, col, set } => {
                let w = col.at(row_at(rows, *src)?);
                u64::from(w) != u64::MAX && MembershipHit::from((*set, w)) == MembershipHit::Absent
            }
            FlatCheck::SignedCC {
                op,
                left_src,
                left_col,
                right_src,
                right_col,
            } => {
                let lv = u64::from(left_col.at(row_at(rows, *left_src)?));
                let rv = u64::from(right_col.at(row_at(rows, *right_src)?));
                lv != u64::MAX
                    && rv != u64::MAX
                    && ord_verdict(*op, lv.cast_signed().cmp(&rv.cast_signed()))
                        == FlatVerdict::Holds
            }
            FlatCheck::SignedCK { op, src, col, val } => {
                let word = u64::from(col.at(row_at(rows, *src)?));
                word != u64::MAX
                    && ord_verdict(*op, word.cast_signed().cmp(&i64::from(*val)))
                        == FlatVerdict::Holds
            }
            FlatCheck::UnsignedCC {
                op,
                left_src,
                left_col,
                right_src,
                right_col,
            } => {
                let lv = u64::from(left_col.at(row_at(rows, *left_src)?));
                let rv = u64::from(right_col.at(row_at(rows, *right_src)?));
                lv != u64::MAX
                    && rv != u64::MAX
                    && ord_verdict(*op, lv.cmp(&rv)) == FlatVerdict::Holds
            }
            FlatCheck::UnsignedCK { op, src, col, val } => {
                let word = u64::from(col.at(row_at(rows, *src)?));
                word != u64::MAX
                    && ord_verdict(*op, word.cmp(&u64::from(*val))) == FlatVerdict::Holds
            }
            FlatCheck::AlwaysFails => false,
            FlatCheck::Fallback(expr) => {
                PredicateOutcome::from(eval(expr, rows)?) == PredicateOutcome::Holds
            }
        };
        if !holds {
            return Ok(FlatVerdict::Fails);
        }
    }
    Ok(FlatVerdict::Holds)
}

/// Evaluate one pre-bound `FlatProj` expression against `rows`.
#[inline]
pub(crate) fn eval_proj<C>(
    proj: &FlatProj<'_, C>,
    rows: &[RowNumber],
    eval: &mut impl FnMut(&Scalar, &[RowNumber]) -> Result<ScalarCell, OperatorFault>,
) -> Result<CellWord, OperatorFault>
where
    C: ColumnRead,
{
    match proj {
        FlatProj::Column { src, col } => Ok(col.at(row_at(rows, *src)?)),
        FlatProj::Value(word) => Ok(*word),
        FlatProj::Fallback(expr) => Ok(eval(expr, rows)?.1),
    }
}
