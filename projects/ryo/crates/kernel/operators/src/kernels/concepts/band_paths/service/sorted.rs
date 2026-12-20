//! Sorted band indexes, search bounds and candidate evaluation.
use super::super::types::{
    BandAttempt, BandEntry, BandIndex, BandInputs, BandKey, BandOrder, BandOutput, BandPlan,
    BoundKindMatch, ConjunctVerdict, EvaluatedBound, MatchedPair, ProbeStop, ProbedAccess,
    Rechecks, RunRange, SearchBounds,
};
use super::predicates;
use crate::compare::concepts::scalar_vm::interface::RegisterMachineServicePort;
use crate::compare::schema::ScalarCell;
use crate::compare::types::{Comparator, PredicateOutcome, Scalar};
use crate::kernels::concepts::band::schema::{BandDomain, BandShape, BandSide, PairPhase};
use crate::kernels::concepts::flat_eval::interface::FlatCompilerServicePort;
use crate::kernels::concepts::flat_eval::schema::ScalarProgram;

use crate::operands::types::ProbeMark;
use crate::operator_catalog::collections::operators::select::types::{Candidates, Selection};
use crate::operator_catalog::concepts::select_execution::schema::Conjuncts;
use crate::operator_catalog::concepts::select_execution::schema::Fallibility;
use crate::operator_catalog::errors::OperatorFault;
use rustc_hash::{FxHashMap, FxHasher};
use ryo_table::column_read::interface::ColumnReadServicePort as _;
use ryo_table::table::types::{CellKind, CellWord, Count, RowNumber};
use ryo_table::table_read::interface::TableReadServicePort as TableRead;
use ryo_tree::tree_read::types::Presence;
use std::hash::Hasher as _;

/// Restrict the sorted layout to the run matching the kept key.
fn lookup_run(index: &BandIndex, key: BandKey) -> Option<&[BandEntry]> {
    let Some(runs) = &index.runs else {
        return Some(&index.layout);
    };
    let range = runs.get(&key)?;
    index
        .layout
        .get(usize::from(range.start)..usize::from(range.end))
}

/// Map a cell word in `domain` into an order-preserving signed 64-bit sort key.
fn to_band_ord(domain: BandDomain, word: CellWord) -> BandOrder {
    let raw = u64::from(word);
    BandOrder(match domain {
        BandDomain::Signed => raw.cast_signed(),
        BandDomain::Unsigned => (raw ^ (1_u64 << 63)).cast_signed(),
    })
}

/// Preserve the direct single-word key and reject missing words before hashing the tail.
fn hash_kept_row(
    mut cells: impl ExactSizeIterator<Item = Result<ScalarCell, OperatorFault>>,
) -> Result<Option<BandKey>, OperatorFault> {
    let Some(first) = cells.next() else {
        return Ok(Some(BandKey(0)));
    };
    let word = u64::from(first?.1);
    if word == u64::MAX {
        return Ok(None);
    }
    if cells.len() == 0 {
        return Ok(Some(BandKey(word)));
    }
    let mut hasher = FxHasher::default();
    hasher.write_u64(word);
    for cell in cells {
        let next = u64::from(cell?.1);
        if next == u64::MAX {
            return Ok(None);
        }
        hasher.write_u64(next);
    }
    Ok(Some(BandKey(hasher.finish())))
}

/// Reject missing values or overflowing strict endpoints immediately, then intersect all bounds.
fn compute_bounds(
    shape: &BandShape<'_>,
    values: impl Iterator<Item = Result<EvaluatedBound, OperatorFault>>,
) -> Result<Option<SearchBounds>, OperatorFault> {
    let (mut lo, mut hi) = (i64::MIN, i64::MAX);
    let mut kind_match = BoundKindMatch::Uniform;
    for bound in values {
        let EvaluatedBound { op, value: val } = bound?;
        if u64::from(val.1) == u64::MAX {
            return Ok(None);
        }
        if val.0 != shape.band_kind {
            kind_match = BoundKindMatch::Mixed;
            continue;
        }
        let bound_val = to_band_ord(shape.band_domain, val.1).0;
        match op {
            Comparator::Greater => {
                if let Some(next) = bound_val.checked_add(1) {
                    lo = lo.max(next);
                } else {
                    return Ok(None);
                }
            }
            Comparator::GreaterOrEqual => lo = lo.max(bound_val),
            Comparator::Less => {
                if let Some(prev) = bound_val.checked_sub(1) {
                    hi = hi.min(prev);
                } else {
                    return Ok(None);
                }
            }
            Comparator::LessOrEqual => hi = hi.min(bound_val),
            Comparator::Equal | Comparator::NotEqual => {}
        }
    }
    if lo > hi {
        return Ok(None);
    }
    Ok(Some(SearchBounds {
        lo: BandOrder(lo),
        hi: BandOrder(hi),
        kind_match,
    }))
}
impl<'scan, 'cols: 'read, 'read: 'scan, S, E, F, P>
    BandAttempt<&BandInputs<'scan, 'read, 'cols, S, P>, &mut BandOutput<E, F>>
where
    S: TableRead + 'cols,
    P: FlatCompilerServicePort<'read, S::Cursor<'cols>>,
    E: RegisterMachineServicePort + 'scan,
    F: FnMut([RowNumber; 2], &mut E) -> Result<(), OperatorFault> + 'scan,
{
    /// Bind every expression before scanning the kept rows.
    fn compile_rechecks<'a>(
        &self,
        shape: &BandShape<'a>,
        rest_checks: &'a ScalarProgram<'a, S::Cursor<'cols>>,
    ) -> Rechecks<'a, S::Cursor<'cols>>
    where
        'read: 'a,
    {
        let compiler = self.read.compiler;
        let keys = shape
            .eqs
            .iter()
            .map(|eq| compiler.compile_value(eq.kept_expr))
            .collect::<Vec<_>>();
        let bounds = shape
            .bounds
            .iter()
            .map(|bound| compiler.compile_value(bound.kept_expr))
            .collect::<Vec<_>>();
        Rechecks {
            key_values: keys,
            bound_values: bounds,
            keys: compiler
                .compile_checks(&shape.eqs.iter().map(|eq| eq.original).collect::<Vec<_>>()),
            bounds: compiler.compile_checks(
                &shape
                    .bounds
                    .iter()
                    .map(|bound| bound.original)
                    .collect::<Vec<_>>(),
            ),
            rest: rest_checks,
        }
    }
    /// Build the sorted probed layout and hash-key run index.
    pub(super) fn build_band_index(
        &self,
        probed_rows: &[RowNumber],
        shape: &BandShape<'_>,
    ) -> Result<BandIndex, OperatorFault> {
        let probed_source = self.source(shape.probed_side)?;
        let band_cursor = probed_source.column(shape.band_col);
        let mut layout = Vec::with_capacity(probed_rows.len());
        for &row in probed_rows {
            let Some(key) = super::hash_words(
                shape
                    .eqs
                    .iter()
                    .map(|eq| probed_source.column(eq.probed_col).at(row)),
                Some(BandKey(0)),
            ) else {
                continue;
            };
            let band_word = band_cursor.at(row);
            if u64::from(band_word) == u64::MAX {
                continue;
            }
            layout.push(BandEntry {
                key,
                order: to_band_ord(shape.band_domain, band_word),
                row,
            });
        }
        layout.sort_unstable();
        let runs = if shape.eqs.is_empty() {
            None
        } else {
            let mut map = FxHashMap::default();
            let mut start = 0_usize;
            while let Some(entry) = layout.get(start) {
                let key = entry.key;
                let mut end = start + 1;
                while layout.get(end).is_some_and(|next| next.key == key) {
                    end += 1;
                }
                let _prior = map.insert(
                    key,
                    RunRange {
                        start: Count::from(start),
                        end: Count::from(end),
                    },
                );
                start = end;
            }
            Some(map)
        };
        Ok(BandIndex { layout, runs })
    }

    /// Decide whether a two-source select should use sorted-band and select its plan.
    pub(super) fn select_band_plan<'a>(
        &self,
        select: &'a Selection,
        args_probe: &ProbeMark,
        phase: PairPhase,
    ) -> Option<BandPlan<'a>> {
        if predicates::has_band_inequality(&select.condition) == Presence::Absent
            || Fallibility::from(&select.condition) == Fallibility::Fallible
        {
            return None;
        }
        match args_probe {
            ProbeMark::Probed(index) if usize::from(*index) == 0 => {
                predicates::classify_band_for_phase(&select.condition, BandSide::Left, phase).map(
                    |shape| BandPlan {
                        shape,
                        stop: ProbeStop::StopOnFirst,
                    },
                )
            }
            ProbeMark::Probed(index) if usize::from(*index) == 1 => {
                predicates::classify_band_for_phase(&select.condition, BandSide::Right, phase).map(
                    |shape| BandPlan {
                        shape,
                        stop: ProbeStop::StopOnFirst,
                    },
                )
            }
            ProbeMark::Unmarked | ProbeMark::Filtered(_) | ProbeMark::Probed(_) => {
                let has_strong_eq = match &select.candidates {
                    Candidates::Pair { left, .. } => {
                        let Conjuncts(conjuncts) = Conjuncts::from(&select.condition);
                        conjuncts.iter().any(|conj| {
                        matches!(
                            conj,
                            Scalar::Compare(Comparator::Equal, lhs_op, rhs_op)
                            if matches!(
                                (lhs_op.as_ref(), rhs_op.as_ref()),
                                (Scalar::Column(src0, col0, kind0), Scalar::Column(src1, _, kind1))
                                | (Scalar::Column(src1, _, kind1), Scalar::Column(src0, col0, kind0))
                                if usize::from(*src0) == 0
                                    && usize::from(*src1) == 1
                                    && *col0 == *left
                                    && kind0 == kind1
                                    && *kind0 != CellKind::File
                            )
                        )
                    })
                    }
                    Candidates::All | Candidates::Literal { .. } | Candidates::Member { .. } => {
                        false
                    }
                };
                if has_strong_eq {
                    return None;
                }
                let shape = match (
                    predicates::classify_band_for_phase(&select.condition, BandSide::Right, phase),
                    predicates::classify_band_for_phase(&select.condition, BandSide::Left, phase),
                ) {
                    (Some(shape_rhs), Some(shape_lhs)) => {
                        let [lhs, rhs] = self.read.inputs?;
                        if usize::from(lhs.rows()) < usize::from(rhs.rows()) {
                            shape_lhs
                        } else {
                            shape_rhs
                        }
                    }
                    (Some(chosen), None) | (None, Some(chosen)) => chosen,
                    (None, None) => return None,
                };
                Some(BandPlan {
                    shape,
                    stop: ProbeStop::Exhaustive,
                })
            }
        }
    }
    /// Verify multi-key equality rechecks, mixed-kind bounds, and compiled residual predicates for one candidate.
    fn candidate_holds(
        self,
        shape: &BandShape<'_>,
        checks: &Rechecks<'_, S::Cursor<'cols>>,
        kind_match: BoundKindMatch,
        cur_pair: [RowNumber; 2],
    ) -> Result<ConjunctVerdict, OperatorFault> {
        if shape.eqs.len() > 1
            && PredicateOutcome::from(self.write.eval.execute_program(&checks.keys, &cur_pair)?)
                == PredicateOutcome::Fails
        {
            return Ok(ConjunctVerdict::Fails);
        }
        if kind_match == BoundKindMatch::Mixed
            && PredicateOutcome::from(self.write.eval.execute_program(&checks.bounds, &cur_pair)?)
                == PredicateOutcome::Fails
        {
            return Ok(ConjunctVerdict::Fails);
        }
        if PredicateOutcome::from(self.write.eval.execute_program(checks.rest, &cur_pair)?)
            == PredicateOutcome::Holds
        {
            Ok(ConjunctVerdict::Holds)
        } else {
            Ok(ConjunctVerdict::Fails)
        }
    }
    /// Choose the single matching probed row for a `StopOnFirst` semi-join within `band_slice`.
    fn pick_semi_match(
        self,
        shape: &BandShape<'_>,
        checks: &Rechecks<'_, S::Cursor<'cols>>,
        band_slice: &[BandEntry],
        probed_access: ProbedAccess,
        kind_match: BoundKindMatch,
        cur: &mut [RowNumber; 2],
    ) -> Result<Option<RowNumber>, OperatorFault> {
        if probed_access == ProbedAccess::KeptOnly
            && shape.eqs.len() <= 1
            && kind_match == BoundKindMatch::Uniform
            && checks.rest.is_empty()
        {
            return Ok(band_slice.first().map(|entry| entry.row));
        }
        if probed_access == ProbedAccess::KeptOnly {
            for entry in band_slice {
                super::set_side(cur, shape.probed_side, entry.row);
                if BandAttempt::from((self.read, &mut *self.write))
                    .candidate_holds(shape, checks, kind_match, *cur)?
                    == ConjunctVerdict::Holds
                {
                    return Ok(Some(entry.row));
                }
            }
            return Ok(None);
        }
        let mut best: Option<RowNumber> = None;
        for entry in band_slice {
            if best.is_some_and(|prior| entry.row >= prior) {
                continue;
            }
            super::set_side(cur, shape.probed_side, entry.row);
            if BandAttempt::from((self.read, &mut *self.write))
                .candidate_holds(shape, checks, kind_match, *cur)?
                == ConjunctVerdict::Holds
            {
                best = Some(entry.row);
            }
        }
        Ok(best)
    }
    /// Probe `index` for every surviving `kept_row`, emitting matching row pairs via `emit`.
    pub(super) fn probe_band_rows(
        self,
        select: &Selection,
        plan: &BandPlan<'_>,
        rest_checks: &ScalarProgram<'_, S::Cursor<'cols>>,
        index: &BandIndex,
        kept_rows: &[RowNumber],
    ) -> Result<(), OperatorFault> {
        let shape = &plan.shape;
        let probed_access = predicates::values_use_source(&select.values, shape.probed_side);
        let mut matched_pairs: Vec<MatchedPair> = Vec::new();
        let mut per_row_probed: Vec<RowNumber> = Vec::new();

        let checks = &self.compile_rechecks(shape, rest_checks);
        for &kept_row in kept_rows {
            let mut cur = [RowNumber::from(0); 2];
            super::set_side(&mut cur, shape.kept_side, kept_row);
            let Some(key) = hash_kept_row(
                checks
                    .key_values
                    .iter()
                    .map(|key| self.write.eval.execute_program(key, &cur)),
            )?
            else {
                continue;
            };
            let Some(run_slice) = lookup_run(index, key) else {
                continue;
            };
            let Some(bounds) = compute_bounds(
                shape,
                shape
                    .bounds
                    .iter()
                    .zip(&checks.bound_values)
                    .map(|(bound, program)| {
                        self.write
                            .eval
                            .execute_program(program, &cur)
                            .map(|value| EvaluatedBound {
                                op: bound.op,
                                value,
                            })
                    }),
            )?
            else {
                continue;
            };
            let a0 = run_slice.partition_point(|entry| entry.order < bounds.lo);
            let a1 = run_slice.partition_point(|entry| entry.order <= bounds.hi);
            let band_slice = run_slice.get(a0..a1.max(a0)).unwrap_or(&[]);
            if band_slice.is_empty() {
                continue;
            }
            match plan.stop {
                ProbeStop::StopOnFirst => {
                    if let Some(p_row) = BandAttempt::from((self.read, &mut *self.write))
                        .pick_semi_match(
                            shape,
                            checks,
                            band_slice,
                            probed_access,
                            bounds.kind_match,
                            &mut cur,
                        )?
                    {
                        super::set_side(&mut cur, shape.probed_side, p_row);
                        (self.write.emit)(cur, &mut self.write.eval)?;
                    }
                }
                ProbeStop::Exhaustive => {
                    per_row_probed.clear();
                    for entry in band_slice {
                        super::set_side(&mut cur, shape.probed_side, entry.row);
                        if BandAttempt::from((self.read, &mut *self.write)).candidate_holds(
                            shape,
                            checks,
                            bounds.kind_match,
                            cur,
                        )? == ConjunctVerdict::Holds
                        {
                            per_row_probed.push(entry.row);
                        }
                    }
                    match shape.kept_side {
                        BandSide::Left => {
                            per_row_probed.sort_unstable();
                            for &p_row in &per_row_probed {
                                (self.write.emit)([kept_row, p_row], &mut self.write.eval)?;
                            }
                        }
                        BandSide::Right => {
                            for &p_row in &per_row_probed {
                                matched_pairs.push(MatchedPair {
                                    left: p_row,
                                    right: kept_row,
                                });
                            }
                        }
                    }
                }
            }
        }
        self.emit_reordered_pairs(matched_pairs)
    }
}
