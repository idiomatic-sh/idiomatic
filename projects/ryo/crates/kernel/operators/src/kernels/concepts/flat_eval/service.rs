//! Compile flattened `Scalar` predicates and projections into tight zero-recursion inner loops.
use super::interface::{
    FlatCompilerServicePort, FlatEvalServicePort, FlatRowsConstructorServicePort,
};
use super::schema::{
    Check, FlatCheck, FlatCol, FlatProj, FlatProjection, FlatVerdict, ScanExtent, ScanFilter,
    SelectScanPlan,
};
use crate::compare::schema::MembershipHit;
use crate::compare::schema::ScalarCell;
use crate::compare::types::{Comparator, Membership, PredicateOutcome, Scalar, WholeNumber};
use crate::operator_catalog::collections::operators::select::types::Candidates;
use crate::operator_catalog::concepts::select_execution::schema::{
    ColumnPredicate, ColumnWordsMatch, Conjuncts, Fallibility,
};
use crate::operator_catalog::errors::OperatorFault;
use crate::steps::types::SourceOrdinal;
use instrumentation::{Instruments, MeasurementCount};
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

impl<C: ColumnRead> FlatCol<'_, C> {
    /// Read via the already selected direct slice or translated cursor.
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
}

/// Native flat compilation policy for one worker.
#[derive(Clone)]
pub(super) struct FlatEvalService<I> {
    /// Observer supplied by the composing worker.
    kit: I,
}
impl<I: Instruments> FlatEvalService<I> {
    /// Bind the observer before opening the source columns.
    pub(super) const fn new(kit: I) -> Self {
        Self { kit }
    }
}
impl<I: Instruments> FlatEvalServicePort for FlatEvalService<I> {
    type Kit = I;
    fn observer(&self) -> &Self::Kit {
        &self.kit
    }
    type Compiler<'a, C: ColumnRead + 'a>
        = FlatCompilerService<'a, Self, C>
    where
        Self: 'a;
}
impl<'a, W: FlatEvalServicePort, C: ColumnRead> From<(&'a W, &'a [Vec<C>])>
    for FlatCompilerService<'a, W, C>
{
    fn from((worker, columns): (&'a W, &'a [Vec<C>])) -> Self {
        Self::new(worker.observer(), columns)
    }
}

/// Predicate and projection compiler scoped to the current set of readers.
pub(super) struct FlatCompilerService<'a, W: FlatEvalServicePort, C> {
    /// Recorder chosen for the executing worker.
    kit: &'a W::Kit,
    /// All readers in source ordinal order.
    columns: &'a [Vec<C>],
}
impl<'a, W: FlatEvalServicePort, C: ColumnRead> FlatCompilerService<'a, W, C> {
    /// Retain the chosen observer alongside this scan's open columns.
    pub(super) const fn new<I>(kit: &'a I, columns: &'a [Vec<C>]) -> Self
    where
        I: Instruments,
        W: FlatEvalServicePort<Kit = I>,
    {
        Self { kit, columns }
    }

    /// Resolve a pre-bound column accessor from `columns[source][col]`, hoisting contiguous slices.
    fn cursor(&self, source: SourceOrdinal, col: ColumnNumber) -> Option<FlatCol<'a, C>> {
        let Ok(col_idx) = usize::try_from(u32::from(col)) else {
            return None;
        };
        let bound = self.columns.get(usize::from(source))?.get(col_idx)?;
        Some(match bound.direct_slice() {
            DirectSlice::Contiguous(slice) => FlatCol::Slice(slice),
            DirectSlice::Translated => FlatCol::Cursor(bound),
        })
    }

    /// Compile a same-kind column-to-column comparison into a `FlatCheck`, if eligible.
    fn compile_col_col<'expr>(
        &self,
        op: Comparator,
        left: &'expr Scalar,
        right: &'expr Scalar,
    ) -> Option<Check<'expr, C>>
    where
        'a: 'expr,
    {
        let (Scalar::Column(ls, lc, lk), Scalar::Column(rs, rc, rk)) = (left, right) else {
            return None;
        };
        if lk != rk {
            return None;
        }
        let (left_col, right_col) = (self.cursor(*ls, *lc)?, self.cursor(*rs, *rc)?);
        match op {
            Comparator::Equal => Some(Check::EqCC {
                left_src: *ls,
                left_col,
                right_src: *rs,
                right_col,
            }),
            Comparator::NotEqual => Some(Check::NeCC {
                left_src: *ls,
                left_col,
                right_src: *rs,
                right_col,
            }),
            Comparator::Less
            | Comparator::LessOrEqual
            | Comparator::Greater
            | Comparator::GreaterOrEqual => match lk {
                CellKind::Number => Some(Check::SignedCC {
                    op,
                    left_src: *ls,
                    left_col,
                    right_src: *rs,
                    right_col,
                }),
                CellKind::Node | CellKind::Span => Some(Check::UnsignedCC {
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
    fn compile_col_val<'expr>(
        &self,
        op: Comparator,
        left: &'expr Scalar,
        right: &'expr Scalar,
    ) -> Option<Check<'expr, C>>
    where
        'a: 'expr,
    {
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
                    return Some(Check::EqCK {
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
                    return Some(Check::NeCK {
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
                        return Some(Check::SignedCK {
                            op: norm_op,
                            src: *src,
                            col: bound_col,
                            val: WholeNumber::from(u64::from(*val).cast_signed()),
                        });
                    }
                    CellKind::Node | CellKind::Span => {
                        return Some(Check::UnsignedCK {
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
    fn compile_compare<'expr>(
        &self,
        op: Comparator,
        left: &'expr Scalar,
        right: &'expr Scalar,
        original: &'expr Scalar,
    ) -> Check<'expr, C>
    where
        'a: 'expr,
    {
        self.compile_col_col(op, left, right)
            .or_else(|| self.compile_col_val(op, left, right))
            .unwrap_or(Check::Fallback(original))
    }
}
impl<'a, W: FlatEvalServicePort, C: ColumnRead> FlatCompilerServicePort<'a, C>
    for FlatCompilerService<'a, W, C>
{
    /// Select a conjunction loan over the compiled readers and the active evaluator.
    fn predicate<'row, E>(
        &self,
    ) -> impl FlatRowsConstructorServicePort<'row, [FlatCheck<'row, C>], E, FlatVerdict>
    where
        C: 'row,
        E: FnMut(&Scalar, &[RowNumber]) -> Result<ScalarCell, OperatorFault> + 'row,
    {
        |compiled: &'row [FlatCheck<'row, C>], fallback: &'row mut E| {
            move |rows: &[RowNumber]| {
                for FlatCheck(check) in compiled {
                    let holds = match check {
                        Check::EqCC {
                            left_src,
                            left_col,
                            right_src,
                            right_col,
                        } => {
                            let lv = u64::from(left_col.at(row_at(rows, *left_src)?));
                            let rv = u64::from(right_col.at(row_at(rows, *right_src)?));
                            lv != u64::MAX && lv == rv
                        }
                        Check::NeCC {
                            left_src,
                            left_col,
                            right_src,
                            right_col,
                        } => {
                            let lv = u64::from(left_col.at(row_at(rows, *left_src)?));
                            let rv = u64::from(right_col.at(row_at(rows, *right_src)?));
                            lv != rv || lv == u64::MAX
                        }
                        Check::EqCK { src, col, val } => col.at(row_at(rows, *src)?) == *val,
                        Check::NeCK { src, col, val } => {
                            let w = col.at(row_at(rows, *src)?);
                            u64::from(w) != u64::MAX && w != *val
                        }
                        Check::InSet { src, col, set } => {
                            let w = col.at(row_at(rows, *src)?);
                            u64::from(w) != u64::MAX
                                && MembershipHit::from((*set, w)) == MembershipHit::Present
                        }
                        Check::NotInSet { src, col, set } => {
                            let w = col.at(row_at(rows, *src)?);
                            u64::from(w) == u64::MAX
                                || MembershipHit::from((*set, w)) == MembershipHit::Absent
                        }
                        Check::NotEqSet { src, col, set } => {
                            let w = col.at(row_at(rows, *src)?);
                            u64::from(w) != u64::MAX
                                && MembershipHit::from((*set, w)) == MembershipHit::Absent
                        }
                        Check::SignedCC {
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
                        Check::SignedCK { op, src, col, val } => {
                            let word = u64::from(col.at(row_at(rows, *src)?));
                            word != u64::MAX
                                && ord_verdict(*op, word.cast_signed().cmp(&i64::from(*val)))
                                    == FlatVerdict::Holds
                        }
                        Check::UnsignedCC {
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
                        Check::UnsignedCK { op, src, col, val } => {
                            let word = u64::from(col.at(row_at(rows, *src)?));
                            word != u64::MAX
                                && ord_verdict(*op, word.cmp(&u64::from(*val)))
                                    == FlatVerdict::Holds
                        }
                        Check::AlwaysFails => false,
                        Check::Fallback(expr) => {
                            PredicateOutcome::from(fallback(expr, rows)?) == PredicateOutcome::Holds
                        }
                    };
                    if !holds {
                        return Ok(FlatVerdict::Fails);
                    }
                }
                Ok(FlatVerdict::Holds)
            }
        }
    }
    /// Select a single output expression under the same scalar policy.
    fn projection<'row, E>(
        &self,
    ) -> impl FlatRowsConstructorServicePort<'row, FlatProj<'row, C>, E, CellWord>
    where
        C: 'row,
        E: FnMut(&Scalar, &[RowNumber]) -> Result<ScalarCell, OperatorFault> + 'row,
    {
        |compiled: &'row FlatProj<'row, C>, fallback: &'row mut E| {
            move |rows: &[RowNumber]| match &compiled.0 {
                FlatProjection::Column { src, col } => Ok(col.at(row_at(rows, *src)?)),
                FlatProjection::Value(word) => Ok(*word),
                FlatProjection::Fallback(expr) => Ok(fallback(expr, rows)?.1),
            }
        }
    }
    /// Choose effective candidates and compile residual checks, stripping constraints already
    /// guaranteed by `select_bucket` or `open_candidates`.
    fn plan_select_scan<'expr>(&self, filter: ScanFilter<'expr>) -> SelectScanPlan<'expr, C>
    where
        'a: 'expr,
    {
        let ScanFilter {
            authored,
            condition,
            input_count,
            extent,
        } = filter;
        let is_single = usize::from(input_count) == 1;
        let skip_bucket_index = is_single
            && matches!(extent, ScanExtent::Bucket(b_col) if match authored {
                Candidates::Literal { column, .. } | Candidates::Member { column, .. } => {
                    *column == b_col
                }
                Candidates::All | Candidates::Pair { .. } => false,
            });
        let candidates = if skip_bucket_index {
            &Candidates::All
        } else {
            authored
        };
        let pure = Fallibility::from(condition) == Fallibility::Pure;
        if !matches!(condition, Scalar::And(..)) {
            if pure
                && is_single
                && let ScanExtent::Bucket(b_col) = extent
                && ColumnWordsMatch::from(ColumnPredicate(condition, 0.into(), b_col))
                    == ColumnWordsMatch::Matched
            {
                return SelectScanPlan {
                    candidates,
                    checks: Vec::new(),
                };
            }
            return SelectScanPlan {
                candidates,
                checks: self.compile_checks(&[condition]),
            };
        }
        let Conjuncts(mut conjuncts) = Conjuncts::from(condition);
        if pure
            && is_single
            && let ScanExtent::Bucket(b_col) = extent
        {
            conjuncts.retain(|conj| {
                ColumnWordsMatch::from(ColumnPredicate(conj, 0.into(), b_col))
                    != ColumnWordsMatch::Matched
            });
        }
        SelectScanPlan {
            candidates,
            checks: self.compile_checks(&conjuncts),
        }
    }

    /// Compile a slice of flattened `Scalar` conjuncts into a `Vec<FlatCheck>`, eliding constant true terms.
    fn compile_checks<'expr>(&self, preds: &[&'expr Scalar]) -> Vec<FlatCheck<'expr, C>>
    where
        'a: 'expr,
    {
        let mut out = Vec::with_capacity(preds.len());
        for &pred in preds {
            match pred {
                Scalar::Value(kind, word) => {
                    if PredicateOutcome::from(ScalarCell(*kind, *word)) != PredicateOutcome::Holds {
                        out.push(FlatCheck(Check::AlwaysFails));
                    }
                }
                Scalar::Compare(op, left, right) => {
                    out.push(FlatCheck(self.compile_compare(*op, left, right, pred)));
                }
                Scalar::MemberSet(left, vk, set, membership) => {
                    if let Scalar::Column(src, col, ck) = left.as_ref()
                        && ck == vk
                        && let Some(bound_col) = self.cursor(*src, *col)
                    {
                        out.push(FlatCheck(match membership {
                            Membership::Inside => Check::InSet {
                                src: *src,
                                col: bound_col,
                                set,
                            },
                            Membership::Outside => Check::NotInSet {
                                src: *src,
                                col: bound_col,
                                set,
                            },
                            Membership::OutsidePresent => Check::NotEqSet {
                                src: *src,
                                col: bound_col,
                                set,
                            },
                        }));
                    } else {
                        out.push(FlatCheck::from(pred));
                    }
                }
                Scalar::Column(..)
                | Scalar::And(..)
                | Scalar::Or(..)
                | Scalar::Not(_)
                | Scalar::Member(..)
                | Scalar::Test(..)
                | Scalar::RejectedPattern(..)
                | Scalar::Call(..) => out.push(FlatCheck::from(pred)),
            }
        }
        out
    }
    fn compile_projections<'expr>(&self, values: &'expr [Scalar]) -> Vec<FlatProj<'expr, C>>
    where
        'a: 'expr,
    {
        let kit = self.kit;
        let point = concat!(module_path!(), stringify!(::compile_projections)).into();
        let start = kit.enter(point);
        let mut out = Vec::with_capacity(values.len());
        for expr in values {
            match expr {
                Scalar::Column(src, col, _) => {
                    if let Some(bound_col) = self.cursor(*src, *col) {
                        out.push(FlatProj(FlatProjection::Column {
                            src: *src,
                            col: bound_col,
                        }));
                    } else {
                        out.push(FlatProj::from(expr));
                    }
                }
                Scalar::Value(_, word) => out.push(FlatProj(FlatProjection::Value(*word))),
                Scalar::Compare(..)
                | Scalar::And(..)
                | Scalar::Or(..)
                | Scalar::Not(_)
                | Scalar::Member(..)
                | Scalar::MemberSet(..)
                | Scalar::Test(..)
                | Scalar::RejectedPattern(..)
                | Scalar::Call(..) => out.push(FlatProj::from(expr)),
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
