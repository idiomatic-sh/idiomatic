//! Compile flattened `Scalar` predicates and projections into tight zero-recursion inner loops.
use super::interface::{
    FlatCompilerServicePort, FlatEvalServicePort, FlatRowsConstructorServicePort,
};
use super::schema::{
    Check, CompiledChecksRequest, FlatBinder, FlatCheck, FlatChecks, FlatCol, FlatProj,
    FlatProjection, FlatProjs, FlatVerdict, ProjectionSource, ScanCompilation, ScanExtent,
    ScanFilter, ScanPurity, SelectScanPlan, SkipColumn, SkipPredicate,
};
use crate::compare::schema::MembershipHit;
use crate::compare::schema::ScalarCell;
use crate::compare::types::{Comparator, Membership, PredicateOutcome, Scalar};
use crate::operator_catalog::collections::operators::select::types::{Candidates, Fallibility};
use crate::operator_catalog::concepts::select_execution::schema::{
    ColumnPredicate, ColumnWordsMatch, Conjuncts,
};
use crate::operator_catalog::errors::OperatorFault;
use crate::steps::types::SourceOrdinal;
use instrumentation::{Instruments, MeasurementCount};
use ryo_table::column_read::interface::ColumnReadServicePort as ColumnRead;
use ryo_table::table::types::{CellWord, RowNumber};
use std::cmp::Ordering;

mod bind;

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
pub(super) struct FlatEvalService<I, Columns = ()> {
    /// Observer supplied by the composing worker.
    kit: I,
    /// Open readers in source order, borrowed only during compilation.
    columns: Columns,
}
impl<I: Instruments> FlatEvalService<I> {
    /// Bind the observer before opening the source columns.
    pub(super) const fn new(kit: I) -> Self {
        Self { kit, columns: () }
    }
}
impl<I: Instruments> FlatEvalServicePort for FlatEvalService<I> {
    type Kit = I;
    fn observer(&self) -> &Self::Kit {
        &self.kit
    }
    type Compiler<'a, C: ColumnRead + 'a>
        = FlatEvalService<&'a I, &'a [&'a [C]]>
    where
        Self: 'a;
}
impl<'a, I: Instruments, B: FlatEvalServicePort<Kit = I>, C> From<(&'a B, &'a [&'a [C]])>
    for FlatEvalService<&'a I, &'a [&'a [C]]>
{
    fn from((worker, columns): (&'a B, &'a [&'a [C]])) -> Self {
        Self {
            kit: worker.observer(),
            columns,
        }
    }
}

impl<'a, I: Instruments, C: ColumnRead> FlatCompilerServicePort<'a, C>
    for FlatEvalService<&'a I, &'a [&'a [C]]>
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
            compiled,
        } = filter;
        let is_single = usize::from(input_count) == 1_usize;
        let bucket_col = match extent {
            ScanExtent::Full => None,
            ScanExtent::Bucket(col) => Some(col),
        };
        let skip_bucket_index = is_single
            && bucket_col.is_some_and(|b_col| match authored {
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
        if is_single && let ScanCompilation::Precompiled { purity, checks } = compiled {
            let skip_bucket = if purity == ScanPurity::Pure {
                SkipColumn::from(bucket_col)
            } else {
                SkipColumn::None
            };
            return SelectScanPlan {
                candidates,
                checks: self.bind_checks(CompiledChecksRequest::Tagged {
                    specs: checks,
                    skip_bucket,
                    skip_pred: SkipPredicate::None,
                    root: condition,
                }),
            };
        }
        let pure = Fallibility::from(condition) == Fallibility::Pure;
        if !matches!(condition, Scalar::And(..)) {
            if pure
                && is_single
                && let Some(b_col) = bucket_col
                && ColumnWordsMatch::from(ColumnPredicate(condition, 0.into(), b_col))
                    == ColumnWordsMatch::Matched
            {
                return SelectScanPlan {
                    candidates,
                    checks: FlatChecks::default(),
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
            && let Some(b_col) = bucket_col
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

    /// Bind precompiled check specs against `self.columns` with zero AST parsing.
    fn bind_checks<'expr>(&self, request: CompiledChecksRequest<'_, 'expr>) -> FlatChecks<'expr, C>
    where
        'a: 'expr,
    {
        FlatBinder {
            columns: self.columns,
        }
        .bind_compiled_checks(request)
    }

    /// Compile a slice of flattened `Scalar` conjuncts into a stack-inline `FlatChecks`, eliding constant true terms.
    fn compile_checks<'expr>(&self, preds: &[&'expr Scalar]) -> FlatChecks<'expr, C>
    where
        'a: 'expr,
    {
        let binder = FlatBinder {
            columns: self.columns,
        };
        let mut out = FlatChecks::default();
        for &pred in preds {
            match pred {
                Scalar::Value(kind, word) => {
                    if PredicateOutcome::from(ScalarCell(*kind, *word)) != PredicateOutcome::Holds {
                        bind::push_check(&mut out, FlatCheck(Check::AlwaysFails));
                    }
                }
                Scalar::Compare(op, left, right) => {
                    bind::push_check(
                        &mut out,
                        FlatCheck(binder.compile_compare(*op, left, right, pred)),
                    );
                }
                Scalar::MemberSet(left, vk, set, membership) => {
                    if let Scalar::Column(src, col, ck) = left.as_ref()
                        && ck == vk
                        && let Some(bound_col) = binder.cursor(*src, *col)
                    {
                        bind::push_check(
                            &mut out,
                            FlatCheck(match membership {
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
                            }),
                        );
                    } else {
                        bind::push_check(&mut out, FlatCheck::from(pred));
                    }
                }
                Scalar::Column(..)
                | Scalar::And(..)
                | Scalar::Or(..)
                | Scalar::Not(_)
                | Scalar::Member(..)
                | Scalar::Test(..)
                | Scalar::RejectedPattern(..)
                | Scalar::Call(..) => bind::push_check(&mut out, FlatCheck::from(pred)),
            }
        }
        out
    }

    fn compile_projections<'expr>(&self, source: ProjectionSource<'expr>) -> FlatProjs<'expr, C>
    where
        'a: 'expr,
    {
        let kit = self.kit;
        let point = concat!(module_path!(), stringify!(::compile_projections)).into();
        let start = kit.enter(point);
        let binder = FlatBinder {
            columns: self.columns,
        };
        let out = match source {
            ProjectionSource::Precompiled { values, specs } => {
                binder.bind_compiled_projections(values, specs)
            }
            ProjectionSource::Dynamic(values) => {
                let mut out = FlatProjs::default();
                for expr in values {
                    match expr {
                        Scalar::Column(src, col, _) => {
                            if let Some(bound_col) = binder.cursor(*src, *col) {
                                bind::push_proj(
                                    &mut out,
                                    FlatProj(FlatProjection::Column {
                                        src: *src,
                                        col: bound_col,
                                    }),
                                );
                            } else {
                                bind::push_proj(&mut out, FlatProj::from(expr));
                            }
                        }
                        Scalar::Value(_, word) => {
                            bind::push_proj(&mut out, FlatProj(FlatProjection::Value(*word)));
                        }
                        Scalar::Compare(..)
                        | Scalar::And(..)
                        | Scalar::Or(..)
                        | Scalar::Not(_)
                        | Scalar::Member(..)
                        | Scalar::MemberSet(..)
                        | Scalar::Test(..)
                        | Scalar::RejectedPattern(..)
                        | Scalar::Call(..) => bind::push_proj(&mut out, FlatProj::from(expr)),
                    }
                }
                out
            }
        };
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
