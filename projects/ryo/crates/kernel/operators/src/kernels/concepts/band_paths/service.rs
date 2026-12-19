//! Bind the reader pair, filter rows and dispatch sorted and pushed scans.
use super::interface::BandPathsServicePort;
use super::types::PairContext;
use super::types::{
    BandAttempt, BandInputs, BandKey, BandOutput, ConjunctVerdict, EquijoinKeys, IndexedCandidate,
    LocalEntry, LocalHashIndex, MatchedPair, RunRange,
};
use crate::compare::schema::ScalarCell;
use crate::compare::types::{PredicateOutcome, Scalar};
#[cfg(test)]
use crate::kernels::concepts::band::schema::BandShape;
use crate::kernels::concepts::band::schema::{
    BandHandled, BandRequest, BandSide, PairPhase, SplitPair,
};
use crate::kernels::concepts::band_path_binding::interface::BandPathBindingServicePort;
use crate::kernels::concepts::flat_eval::interface::FlatCompilerServicePort;
use crate::kernels::concepts::flat_eval::schema::{
    CompiledChecksRequest, FlatVerdict, SkipColumn, SkipPredicate,
};
use crate::kernels::concepts::flat_rows::interface::FlatRowsServicePort as _;
use crate::operands::types::ProbeMark;
use crate::operator_catalog::collections::operators::select::types::{
    CachedCandidate, Candidates, CompiledPairPlan, FileOnlyCross, Selection, TaggedCheckSpec,
};
use crate::operator_catalog::concepts::paired_columns::schema::RowNumbers;
use crate::operator_catalog::concepts::select_execution::schema::PairDirection;
use crate::operator_catalog::errors::OperatorFault;
use instrumentation::Instruments;
use rustc_hash::{FxHashMap, FxHasher};
use ryo_table::column_read::interface::ColumnReadServicePort as _;
use ryo_table::table::schema::ColumnNumber;
use ryo_table::table::types::{CellKind, CellWord, Count, DirectSlice, RowNumber};
use ryo_table::table_read::interface::TableReadServicePort as TableRead;
use ryo_tree::tree_read::types::Presence;
use std::hash::Hasher as _;

mod compiled_equijoin;
mod equijoin;
mod partner;
mod predicates;
mod sorted;

/// Write a row ordinal into `side` of a two-source row pair without panicking.
fn set_side(pair: &mut [RowNumber; 2], side: BandSide, row: RowNumber) {
    match side {
        BandSide::Left => pair[0] = row,
        BandSide::Right => pair[1] = row,
    }
}

/// Maximum contiguous single-source row count scanned linearly in `collect_filtered_rows`.
const SMALL_FILTER_SCAN_LIMIT: usize = 128;

/// Decompose a two-source select condition for sorted-band execution with `probed_side` sorted.
#[cfg(test)]
pub(super) fn classify_band(condition: &Scalar, probed_side: BandSide) -> Option<BandShape<'_>> {
    predicates::classify_band_for_phase(condition, probed_side, PairPhase::CrossFile)
}

/// Hash composite keys in column order. A missing word rejects the entire key.
/// A band with no partition columns uses a single run, unlike local joins.
#[inline]
fn hash_words(
    mut words: impl ExactSizeIterator<Item = CellWord>,
    empty: Option<BandKey>,
) -> Option<BandKey> {
    match words.len() {
        0 => empty,
        1 => {
            let word = u64::from(words.next()?);
            (word != u64::MAX).then_some(BandKey(word))
        }
        _ => {
            let mut hasher = FxHasher::default();
            for word in words {
                let word = u64::from(word);
                if word == u64::MAX {
                    return None;
                }
                hasher.write_u64(word);
            }
            Some(BandKey(hasher.finish()))
        }
    }
}

/// Group non-null local keys into contiguous runs.
fn build_local_index(
    rows_with_keys: impl ExactSizeIterator<Item = Option<LocalEntry>>,
) -> LocalHashIndex {
    let mut entries = Vec::with_capacity(rows_with_keys.len());
    entries.extend(rows_with_keys.flatten());
    entries.sort_unstable();
    let mut rows = Vec::with_capacity(entries.len());
    let mut runs = FxHashMap::default();
    let mut start = 0_usize;
    while let Some(first) = entries.get(start) {
        let key = first.key;
        let mut end = start + 1;
        while entries.get(end).is_some_and(|next| next.key == key) {
            end += 1;
        }
        let row_start = rows.len();
        for entry in entries.get(start..end).unwrap_or(&[]) {
            rows.push(entry.row);
        }
        let _prior = runs.insert(
            key,
            RunRange {
                start: Count::from(row_start),
                end: Count::from(rows.len()),
            },
        );
        start = end;
    }
    LocalHashIndex { rows, runs }
}

/// Stop at the first rejected constant without evaluating later operands.
fn conjunction(
    values: impl Iterator<Item = Result<ScalarCell, OperatorFault>>,
) -> Result<ConjunctVerdict, OperatorFault> {
    for value in values {
        if PredicateOutcome::from(value?) != PredicateOutcome::Holds {
            return Ok(ConjunctVerdict::Fails);
        }
    }
    Ok(ConjunctVerdict::Holds)
}

/// A scan binds one reader pair and one publication stream for both algorithms.
#[derive(Clone)]
pub(super) struct BandPathsService<I, R, W> {
    /// Recorder for ordered and pushed attempts.
    kit: I,
    /// Reader and compiler chosen for this scan.
    read: R,
    /// The retained evaluator and publisher.
    write: W,
}
impl<I: Instruments> BandPathsService<I, (), ()> {
    /// Keep the chosen observer on the worker between scans.
    pub(super) const fn new(kit: I) -> Self {
        Self {
            kit,
            read: (),
            write: (),
        }
    }
}

impl<I: Instruments> BandPathBindingServicePort for BandPathsService<I, (), ()> {
    type Kit = I;
    fn observer(&self) -> &I {
        &self.kit
    }
    type Paths<'scan, 'read, 'cols, S, P, E, F>
        = BandPathsService<&'scan I, BandInputs<'scan, 'read, 'cols, S, P>, BandOutput<E, F>>
    where
        Self: 'scan,
        'cols: 'read,
        'read: 'scan,
        S: TableRead + 'cols,
        P: FlatCompilerServicePort<'read, S::Cursor<'cols>> + 'scan,
        E: FnMut(&Scalar, &[RowNumber]) -> Result<ScalarCell, OperatorFault> + 'scan,
        F: FnMut([RowNumber; 2], &mut E) -> Result<(), OperatorFault> + 'scan;
}

impl<
    'inputs,
    'scan,
    'cols: 'read,
    'read: 'scan,
    B: BandPathBindingServicePort<Kit = I>,
    I: Instruments,
    S,
    E,
    F,
    P,
>
    From<(
        &'scan B,
        &'inputs [&'scan S],
        PairContext<'read, S::Cursor<'cols>>,
        &'scan P,
        E,
        F,
    )> for BandPathsService<&'scan I, BandInputs<'scan, 'read, 'cols, S, P>, BandOutput<E, F>>
where
    S: TableRead + 'cols,
    P: FlatCompilerServicePort<'read, S::Cursor<'cols>>,
    E: FnMut(&Scalar, &[RowNumber]) -> Result<ScalarCell, OperatorFault> + 'scan,
    F: FnMut([RowNumber; 2], &mut E) -> Result<(), OperatorFault> + 'scan,
{
    fn from(
        (policy, sources, ctx, compiler, eval, emit): (
            &'scan B,
            &'inputs [&'scan S],
            PairContext<'read, S::Cursor<'cols>>,
            &'scan P,
            E,
            F,
        ),
    ) -> Self {
        let inputs = match sources {
            [left, right] => Some([*left, *right]),
            _ => None,
        };
        Self {
            kit: policy.observer(),
            read: BandInputs {
                inputs,
                ctx,
                compiler,
            },
            write: BandOutput { eval, emit },
        }
    }
}
impl<'scan, 'cols: 'read, 'read: 'scan, S, E, F, P>
    BandAttempt<&BandInputs<'scan, 'read, 'cols, S, P>, &mut BandOutput<E, F>>
where
    S: TableRead + 'cols,
    P: FlatCompilerServicePort<'read, S::Cursor<'cols>>,
    E: FnMut(&Scalar, &[RowNumber]) -> Result<ScalarCell, OperatorFault> + 'scan,
    F: FnMut([RowNumber; 2], &mut E) -> Result<(), OperatorFault> + 'scan,
{
    /// Resolve either side without introducing a second reader selection in the plan.
    fn source(&self, side: BandSide) -> Result<&'scan S, OperatorFault> {
        let [left, right] = self.read.inputs.ok_or(OperatorFault::ShapeMismatch)?;
        Ok(match side {
            BandSide::Left => left,
            BandSide::Right => right,
        })
    }
    /// Collect the rows of `source` that satisfy `preds`, using piece-routed lookups when an indexable predicate exists.
    fn collect_filtered_rows(
        self,
        side: BandSide,
        preds: &[&Scalar],
    ) -> Result<Vec<RowNumber>, OperatorFault> {
        let source = self.source(side)?;
        let columns = self.read.ctx.columns;
        let phase = self.read.ctx.phase;
        let mut cur = [RowNumber::from(0); 2];
        if preds.is_empty() {
            return Ok(RowNumbers::try_from(source.rows())?.collect());
        }
        if let Some(IndexedCandidate {
            index: cand_idx,
            candidate,
        }) = predicates::best_single_candidate(preds, side)
        {
            let skip_index = usize::from(source.rows()) <= SMALL_FILTER_SCAN_LIMIT
                && (phase == PairPhase::CrossFile
                    || match &candidate {
                        Candidates::Literal { column, .. } | Candidates::Member { column, .. } => {
                            columns
                                .get(usize::from(predicates::side_ordinal(side)))
                                .and_then(|cols| {
                                    cols.get(
                                        usize::try_from(u32::from(*column)).unwrap_or(usize::MAX),
                                    )
                                })
                                .is_some_and(|cursor| {
                                    matches!(cursor.direct_slice(), DirectSlice::Contiguous(_))
                                })
                        }
                        Candidates::All | Candidates::Pair { .. } => false,
                    });
            if !skip_index {
                let mut initial = Vec::new();
                match candidate {
                    Candidates::Literal { column, key } => {
                        TableRead::matching(source, column, key, &mut initial);
                    }
                    Candidates::Member { column, keys } => {
                        for &key in keys.as_ref() {
                            initial.extend(source.find(column, key.0.into()));
                        }
                        initial.sort_unstable();
                        initial.dedup();
                    }
                    Candidates::All | Candidates::Pair { .. } => {}
                }
                let residual = preds
                    .iter()
                    .enumerate()
                    .filter_map(|(idx, &pred)| (idx != usize::from(cand_idx)).then_some(pred))
                    .collect::<Vec<_>>();
                let checks = self.read.compiler.compile_checks(&residual);
                if checks.is_empty() {
                    return Ok(initial);
                }
                let mut kept = Vec::with_capacity(initial.len());
                let mut predicate = self.read.compiler.predicate()(&checks, &mut self.write.eval);
                for row in initial {
                    set_side(&mut cur, side, row);
                    if predicate.evaluate(&cur)? == FlatVerdict::Holds {
                        kept.push(row);
                    }
                }
                return Ok(kept);
            }
        }
        let checks = self.read.compiler.compile_checks(preds);
        if checks.is_empty() {
            return Ok(RowNumbers::try_from(source.rows())?.collect());
        }
        let mut kept = Vec::new();
        let mut predicate = self.read.compiler.predicate()(&checks, &mut self.write.eval);
        for row in RowNumbers::try_from(source.rows())? {
            set_side(&mut cur, side, row);
            if predicate.evaluate(&cur)? == FlatVerdict::Holds {
                kept.push(row);
            }
        }
        Ok(kept)
    }
    /// Collect rows of `source` satisfying precompiled tagged checks, using `candidate` when selective.
    fn collect_filtered_rows_compiled(
        self,
        side: BandSide,
        specs: &[TaggedCheckSpec],
        bucket: Option<ColumnNumber>,
        candidate: Option<&CachedCandidate>,
        root: &Scalar,
    ) -> Result<Vec<RowNumber>, OperatorFault> {
        let source = self.source(side)?;
        let columns = self.read.ctx.columns;
        let phase = self.read.ctx.phase;
        let mut cur = [RowNumber::from(0); 2];
        if specs.is_empty() {
            return Ok(RowNumbers::try_from(source.rows())?.collect());
        }
        if let Some(cached) = candidate {
            let skip_index = usize::from(source.rows()) <= SMALL_FILTER_SCAN_LIMIT
                && (phase == PairPhase::CrossFile
                    || columns
                        .get(usize::from(predicates::side_ordinal(side)))
                        .and_then(|cols| {
                            cols.get(
                                usize::try_from(u32::from(cached.column)).unwrap_or(usize::MAX),
                            )
                        })
                        .is_some_and(|cursor| {
                            matches!(cursor.direct_slice(), DirectSlice::Contiguous(_))
                        }));
            if !skip_index {
                let mut initial = Vec::new();
                match &cached.candidate {
                    Candidates::Literal { column, key } => {
                        TableRead::matching(source, *column, *key, &mut initial);
                    }
                    Candidates::Member { column, keys } => {
                        for &key in keys.as_ref() {
                            initial.extend(source.find(*column, key.0.into()));
                        }
                        initial.sort_unstable();
                        initial.dedup();
                    }
                    Candidates::All | Candidates::Pair { .. } => {}
                }
                let checks = self
                    .read
                    .compiler
                    .bind_checks(CompiledChecksRequest::Tagged {
                        specs,
                        skip_bucket: SkipColumn::from(bucket),
                        skip_pred: SkipPredicate::Index(cached.pred_index),
                        root,
                    });
                if checks.is_empty() {
                    return Ok(initial);
                }
                let mut kept = Vec::with_capacity(initial.len());
                let mut predicate = self.read.compiler.predicate()(&checks, &mut self.write.eval);
                for row in initial {
                    set_side(&mut cur, side, row);
                    if predicate.evaluate(&cur)? == FlatVerdict::Holds {
                        kept.push(row);
                    }
                }
                return Ok(kept);
            }
        }
        let checks = self
            .read
            .compiler
            .bind_checks(CompiledChecksRequest::Tagged {
                specs,
                skip_bucket: SkipColumn::from(bucket),
                skip_pred: SkipPredicate::None,
                root,
            });
        if checks.is_empty() {
            return Ok(RowNumbers::try_from(source.rows())?.collect());
        }
        let mut kept = Vec::new();
        let mut predicate = self.read.compiler.predicate()(&checks, &mut self.write.eval);
        for row in RowNumbers::try_from(source.rows())? {
            set_side(&mut cur, side, row);
            if predicate.evaluate(&cur)? == FlatVerdict::Holds {
                kept.push(row);
            }
        }
        Ok(kept)
    }
    /// Execute a pushed two-source selection using its precompiled `CompiledPairPlan`.
    fn run_pushed_compiled(
        self,
        compiled: &CompiledPairPlan,
        select: &Selection,
        stop_on_first: Option<PairDirection>,
    ) -> Result<BandHandled, OperatorFault> {
        if !compiled.constants.is_empty() {
            let const_checks = self
                .read
                .compiler
                .bind_checks(CompiledChecksRequest::Entries {
                    entries: &compiled.constants,
                    root: &select.condition,
                });
            if !const_checks.is_empty()
                && self.read.compiler.predicate()(&const_checks, &mut self.write.eval)
                    .evaluate(&[RowNumber::from(0); 2])?
                    != FlatVerdict::Holds
            {
                return Ok(BandHandled::Handled);
            }
        }
        match &select.candidates {
            Candidates::Pair { left, right } => {
                let file_only_in_single_file = matches!(
                    self.read.ctx.phase,
                    PairPhase::SingleFile | PairPhase::SingleFileClean
                ) && compiled.file_only_cross
                    == FileOnlyCross::OnlyFile;
                if file_only_in_single_file {
                    self.run_cartesian_pushed_compiled(compiled, &select.condition, stop_on_first)
                } else {
                    self.run_equijoin_pushed_compiled(
                        compiled,
                        &select.condition,
                        EquijoinKeys {
                            left: *left,
                            right: *right,
                        },
                        stop_on_first,
                    )
                }
            }
            Candidates::All | Candidates::Literal { .. } | Candidates::Member { .. } => {
                self.run_cartesian_pushed_compiled(compiled, &select.condition, stop_on_first)
            }
        }?;
        Ok(BandHandled::Handled)
    }
    /// Run a two-source Cartesian select from `CompiledPairPlan` with zero AST/Vec planning allocs.
    fn run_cartesian_pushed_compiled(
        self,
        compiled: &CompiledPairPlan,
        root: &Scalar,
        stop_on_first: Option<PairDirection>,
    ) -> Result<(), OperatorFault> {
        let left_bucket = self.read.ctx.bucketed[0];
        let left_cand = predicates::select_cached_candidate(
            compiled.left_candidate.as_ref(),
            compiled.left_alt_candidate.as_ref(),
            left_bucket,
        );
        let left_rows = BandAttempt::from((self.read, &mut *self.write))
            .collect_filtered_rows_compiled(
                BandSide::Left,
                &compiled.left_checks,
                left_bucket,
                left_cand,
                root,
            )?;
        if left_rows.is_empty() {
            return Ok(());
        }
        let right_bucket = self.read.ctx.bucketed[1];
        let right_cand = predicates::select_cached_candidate(
            compiled.right_candidate.as_ref(),
            compiled.right_alt_candidate.as_ref(),
            right_bucket,
        );
        let right_rows = BandAttempt::from((self.read, &mut *self.write))
            .collect_filtered_rows_compiled(
                BandSide::Right,
                &compiled.right_checks,
                right_bucket,
                right_cand,
                root,
            )?;
        if right_rows.is_empty() {
            return Ok(());
        }
        let elide_file = if self.read.ctx.phase == PairPhase::SingleFileClean {
            Presence::Present
        } else {
            Presence::Absent
        };
        let cross_checks = self
            .read
            .compiler
            .bind_checks(CompiledChecksRequest::Cross {
                specs: &compiled.cross_checks,
                elide_primary: Presence::Absent,
                elide_file,
                root,
            });
        if stop_on_first == Some(PairDirection::Reversed) {
            for &r_row in &right_rows {
                for &l_row in &left_rows {
                    let pair = [l_row, r_row];
                    if cross_checks.is_empty()
                        || self.read.compiler.predicate()(&cross_checks, &mut self.write.eval)
                            .evaluate(&pair)?
                            == FlatVerdict::Holds
                    {
                        (self.write.emit)(pair, &mut self.write.eval)?;
                        break;
                    }
                }
            }
        } else {
            for &l_row in &left_rows {
                for &r_row in &right_rows {
                    let pair = [l_row, r_row];
                    if cross_checks.is_empty()
                        || self.read.compiler.predicate()(&cross_checks, &mut self.write.eval)
                            .evaluate(&pair)?
                            == FlatVerdict::Holds
                    {
                        (self.write.emit)(pair, &mut self.write.eval)?;
                        if stop_on_first.is_some() {
                            break;
                        }
                    }
                }
            }
        }
        Ok(())
    }
    /// Emit buffered pairs restored into `(lhs, rhs)` encounter order.
    fn emit_reordered_pairs(
        self,
        mut matched_pairs: Vec<MatchedPair>,
    ) -> Result<(), OperatorFault> {
        if !matched_pairs.is_empty() {
            matched_pairs.sort_unstable();
            for pair in matched_pairs {
                (self.write.emit)([pair.left, pair.right], &mut self.write.eval)?;
            }
        }
        Ok(())
    }
    /// Run a two-source Cartesian select after pushing single-source filters onto both sides.
    fn run_cartesian_pushed(
        self,
        split: &SplitPair<'_>,
        stop_on_first: Option<PairDirection>,
    ) -> Result<(), OperatorFault> {
        let left_preds =
            predicates::strip_bucketed(&split.left, BandSide::Left, self.read.ctx.bucketed[0]);
        let left_rows = BandAttempt::from((self.read, &mut *self.write))
            .collect_filtered_rows(BandSide::Left, &left_preds)?;
        if left_rows.is_empty() {
            return Ok(());
        }
        let right_preds =
            predicates::strip_bucketed(&split.right, BandSide::Right, self.read.ctx.bucketed[1]);
        let right_rows = BandAttempt::from((self.read, &mut *self.write))
            .collect_filtered_rows(BandSide::Right, &right_preds)?;
        if right_rows.is_empty() {
            return Ok(());
        }
        let filtered_cross: Vec<&Scalar>;
        let cross_slice = if self.read.ctx.phase == PairPhase::SingleFileClean {
            filtered_cross = split
                .cross
                .iter()
                .copied()
                .filter(|conj| {
                    predicates::cross_equality(conj).is_none_or(|eq| eq.kind != CellKind::File)
                })
                .collect();
            filtered_cross.as_slice()
        } else {
            split.cross.as_slice()
        };
        let cross_checks = self.read.compiler.compile_checks(cross_slice);
        if stop_on_first == Some(PairDirection::Reversed) {
            for &r_row in &right_rows {
                for &l_row in &left_rows {
                    let pair = [l_row, r_row];
                    if cross_checks.is_empty()
                        || self.read.compiler.predicate()(&cross_checks, &mut self.write.eval)
                            .evaluate(&pair)?
                            == FlatVerdict::Holds
                    {
                        (self.write.emit)(pair, &mut self.write.eval)?;
                        break;
                    }
                }
            }
        } else {
            for &l_row in &left_rows {
                for &r_row in &right_rows {
                    let pair = [l_row, r_row];
                    if cross_checks.is_empty()
                        || self.read.compiler.predicate()(&cross_checks, &mut self.write.eval)
                            .evaluate(&pair)?
                            == FlatVerdict::Holds
                    {
                        (self.write.emit)(pair, &mut self.write.eval)?;
                        if stop_on_first.is_some() {
                            break;
                        }
                    }
                }
            }
        }
        Ok(())
    }
}

impl<'scan, 'cols: 'read, 'read: 'scan, I: Instruments, S, E, F, P> BandPathsServicePort
    for BandPathsService<&'scan I, BandInputs<'scan, 'read, 'cols, S, P>, BandOutput<E, F>>
where
    S: TableRead + 'cols,
    P: FlatCompilerServicePort<'read, S::Cursor<'cols>>,
    E: FnMut(&Scalar, &[RowNumber]) -> Result<ScalarCell, OperatorFault> + 'scan,
    F: FnMut([RowNumber; 2], &mut E) -> Result<(), OperatorFault> + 'scan,
{
    fn sorted(&mut self, request: BandRequest<'_>) -> Result<BandHandled, OperatorFault> {
        self.kit
            .measure_result(concat!(module_path!(), stringify!(::sorted)).into(), || {
                let BandRequest {
                    select,
                    probe: args_probe,
                } = request;
                if select.plan.proj_specs.is_some() && select.plan.has_band_ineq == Presence::Absent
                {
                    return Ok(BandHandled::Fallback);
                }
                let Some([lhs, rhs]) = self.read.inputs else {
                    return Ok(BandHandled::Fallback);
                };
                let Some(plan) = BandAttempt::from((&self.read, &mut self.write)).select_band_plan(
                    select,
                    args_probe,
                    self.read.ctx.phase,
                ) else {
                    return Ok(BandHandled::Fallback);
                };
                if usize::from(lhs.rows()) == 0 || usize::from(rhs.rows()) == 0 {
                    return Ok(BandHandled::Handled);
                }
                if conjunction(
                    plan.shape
                        .constants
                        .iter()
                        .map(|term| (self.write.eval)(term, &[RowNumber::from(0); 2])),
                )? != ConjunctVerdict::Holds
                {
                    return Ok(BandHandled::Handled);
                }
                let kept_bucket = match plan.shape.kept_side {
                    BandSide::Left => self.read.ctx.bucketed[0],
                    BandSide::Right => self.read.ctx.bucketed[1],
                };
                let probed_bucket = match plan.shape.probed_side {
                    BandSide::Left => self.read.ctx.bucketed[0],
                    BandSide::Right => self.read.ctx.bucketed[1],
                };
                let kept_filters = predicates::strip_bucketed(
                    &plan.shape.kept_filters,
                    plan.shape.kept_side,
                    kept_bucket,
                );
                let kept_rows = BandAttempt::from((&self.read, &mut self.write))
                    .collect_filtered_rows(plan.shape.kept_side, &kept_filters)?;
                if kept_rows.is_empty() {
                    return Ok(BandHandled::Handled);
                }
                let probed_filters = predicates::strip_bucketed(
                    &plan.shape.probed_filters,
                    plan.shape.probed_side,
                    probed_bucket,
                );
                let probed_rows = BandAttempt::from((&self.read, &mut self.write))
                    .collect_filtered_rows(plan.shape.probed_side, &probed_filters)?;
                if probed_rows.is_empty() {
                    return Ok(BandHandled::Handled);
                }
                let index = BandAttempt::from((&self.read, &mut self.write))
                    .build_band_index(&probed_rows, &plan.shape)?;
                if index.layout.is_empty() {
                    return Ok(BandHandled::Handled);
                }
                let rest_checks = self.read.compiler.compile_checks(&plan.shape.rest);
                BandAttempt::from((&self.read, &mut self.write)).probe_band_rows(
                    select,
                    &plan,
                    &rest_checks,
                    &index,
                    &kept_rows,
                )?;
                Ok(BandHandled::Handled)
            })
    }
    fn pushed(&mut self, request: BandRequest<'_>) -> Result<BandHandled, OperatorFault> {
        self.kit
            .measure_result(concat!(module_path!(), stringify!(::pushed)).into(), || {
                if self.read.inputs.is_none() {
                    return Ok(BandHandled::Fallback);
                }
                let BandRequest {
                    select,
                    probe: args_probe,
                } = request;
                let stop_on_first = match args_probe {
                    ProbeMark::Probed(index) if usize::from(*index) == 0_usize => {
                        Some(PairDirection::Reversed)
                    }
                    ProbeMark::Probed(index) if usize::from(*index) == 1_usize => {
                        Some(PairDirection::Forward)
                    }
                    ProbeMark::Unmarked | ProbeMark::Filtered(_) | ProbeMark::Probed(_) => None,
                };
                if select.plan.proj_specs.is_some()
                    && let Some(compiled) = select.plan.pair.as_deref()
                {
                    return BandAttempt::from((&self.read, &mut self.write)).run_pushed_compiled(
                        compiled,
                        select,
                        stop_on_first,
                    );
                }
                let Some(split) = predicates::split_pair(&select.condition) else {
                    return Err(OperatorFault::ShapeMismatch);
                };
                if conjunction(
                    split
                        .constants
                        .iter()
                        .map(|term| (self.write.eval)(term, &[RowNumber::from(0); 2])),
                )? != ConjunctVerdict::Holds
                {
                    return Ok(BandHandled::Handled);
                }
                match &select.candidates {
                    Candidates::Pair { left, right } => {
                        let file_only_in_single_file = matches!(
                            self.read.ctx.phase,
                            PairPhase::SingleFile | PairPhase::SingleFileClean
                        ) && split
                            .cross
                            .iter()
                            .filter_map(|conj| predicates::cross_equality(conj))
                            .all(|eq| eq.kind == CellKind::File);
                        if file_only_in_single_file {
                            BandAttempt::from((&self.read, &mut self.write))
                                .run_cartesian_pushed(&split, stop_on_first)
                        } else {
                            BandAttempt::from((&self.read, &mut self.write)).run_equijoin_pushed(
                                &split,
                                EquijoinKeys {
                                    left: *left,
                                    right: *right,
                                },
                                stop_on_first,
                            )
                        }
                    }
                    Candidates::All | Candidates::Literal { .. } | Candidates::Member { .. } => {
                        BandAttempt::from((&self.read, &mut self.write))
                            .run_cartesian_pushed(&split, stop_on_first)
                    }
                }?;
                Ok(BandHandled::Handled)
            })
    }
}
