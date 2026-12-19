//! Plan and execute pushed equijoins, preserving encounter order.
use super::super::types::{
    BandAttempt, BandInputs, BandKey, BandOutput, DriverFilter, DriverMatch, DriverRunState,
    DriverStep, EquijoinKeys, EquijoinPlan, LocalEntry, LocalHashIndex, MatchedPair,
    MatchedSemiPair, OutputOrder, PartnerChoiceInput, PartnerPreds, PartnerProbe, PartnerStep,
    PreparedSides, ProbeStop, RowBitmap, RowPresence, ScanPartnerState, ScanStep, TableProbeMode,
};
use super::SMALL_FILTER_SCAN_LIMIT;
use super::predicates;
use crate::compare::schema::ScalarCell;
use crate::compare::types::Scalar;
use crate::kernels::concepts::band::schema::{BandSide, SplitPair};
use crate::kernels::concepts::flat_eval::interface::FlatCompilerServicePort;
use crate::kernels::concepts::flat_eval::schema::{FlatChecks, FlatVerdict};
use crate::kernels::concepts::flat_rows::interface::FlatRowsServicePort as _;
use crate::operator_catalog::concepts::paired_columns::schema::RowNumbers;
use crate::operator_catalog::concepts::select_execution::schema::PairDirection;
use crate::operator_catalog::errors::OperatorFault;
use ryo_table::column_read::interface::ColumnReadServicePort as _;
use ryo_table::row_lookup::types::ColumnLookup;
use ryo_table::table::types::{CellWord, Count, DirectSlice, MatchedRows, RowNumber};
use ryo_table::table_read::interface::TableReadServicePort as TableRead;

/// Golden-ratio multiplier for 64-bit Bloom prefiltering in single-column `ScanPartner`.
const SCAN_BLOOM_MUL: u64 = 0x517c_c1b7_2722_0a95;

/// Compute the 64-bit Bloom bit mask for one key word using its top 6 hash bits.
#[inline]
const fn scan_bloom_bit(raw: u64) -> u64 {
    let shift = raw.wrapping_mul(SCAN_BLOOM_MUL).to_le_bytes()[7] >> 2_u8;
    1_u64 << shift
}

/// Deterministic key prefilter built from `kept_rows` for single-column contiguous `ScanPartner`.
#[derive(Clone, Copy)]
enum ScanKeyFilter {
    /// No single-column key filter available (multi-column composite join).
    Composite,
    /// Exactly one distinct non-null driver key; match directly without probing `FxHashMap`.
    Single {
        /// The sole driver key.
        key: CellWord,
        /// The sole driver row range in `driver_index.rows`.
        range: super::super::types::RunRange,
    },
    /// Multiple distinct non-null driver keys; prefilter with inclusive range + 64-bit Bloom mask.
    Multi {
        /// Minimum non-null driver key.
        min: u64,
        /// Maximum non-null driver key.
        max: u64,
        /// 64-bit Bloom bitset over `scan_bloom_bit(key)`.
        bloom: u64,
    },
}

/// Look up a non-null key in a pre-resolved dense CSR postings slice.
#[inline]
fn dense_non_null_rows<'a>(
    base: u64,
    present_buckets: u64,
    offsets: &[RowNumber],
    rows: &'a [RowNumber],
    key: CellWord,
) -> &'a [RowNumber] {
    let delta = u64::from(key).wrapping_sub(base);
    if delta >= present_buckets {
        return &[];
    }
    let slot = usize::try_from(delta).unwrap_or(usize::MAX);
    let Some(&[start, end]) = offsets.get(slot..).and_then(|tail| tail.first_chunk::<2>()) else {
        return &[];
    };
    rows.get(
        usize::try_from(u32::from(start)).unwrap_or(usize::MAX)
            ..usize::try_from(u32::from(end)).unwrap_or(usize::MAX),
    )
    .unwrap_or_default()
}

/// Test whether `row` is marked present in `bitmap`.
#[inline]
fn bitmap_contains(bitmap: &RowBitmap, row: RowNumber) -> RowPresence {
    let idx = usize::try_from(u32::from(row)).unwrap_or(usize::MAX);
    if bitmap
        .words
        .get(idx / 64)
        .is_some_and(|word| (word.0 & (1_u64 << (idx % 64))) != 0)
    {
        RowPresence::Present
    } else {
        RowPresence::Absent
    }
}

/// Look up the contiguous run for a non-null local index key.
fn local_rows(index: &LocalHashIndex, key: Option<BandKey>) -> Option<&[RowNumber]> {
    let range = index.runs.get(&key?)?;
    Some(
        index
            .rows
            .get(usize::from(range.start)..usize::from(range.end))
            .unwrap_or(&[]),
    )
}

impl<'scan, 'cols: 'read, 'read: 'scan, S, E, F, P>
    BandAttempt<&BandInputs<'scan, 'read, 'cols, S, P>, &mut BandOutput<E, F>>
where
    S: TableRead + 'cols,
    P: FlatCompilerServicePort<'read, S::Cursor<'cols>>,
    E: FnMut(&Scalar, &[RowNumber]) -> Result<ScalarCell, OperatorFault> + 'scan,
    F: FnMut([RowNumber; 2], &mut E) -> Result<(), OperatorFault> + 'scan,
{
    /// Pre-filter whichever sides carry an indexable single-source predicate and choose join direction.
    fn prepare_equijoin_sides<'b, 'a>(
        self,
        split: &'b SplitPair<'a>,
        stop_on_first: Option<PairDirection>,
    ) -> Result<Option<PreparedSides<'b, 'a>>, OperatorFault> {
        let [lhs, rhs] = self.read.inputs.ok_or(OperatorFault::ShapeMismatch)?;
        let left_preds =
            predicates::strip_bucketed(&split.left, BandSide::Left, self.read.ctx.bucketed[0]);
        let right_preds =
            predicates::strip_bucketed(&split.right, BandSide::Right, self.read.ctx.bucketed[1]);
        let left_indexed = if !left_preds.is_empty()
            && usize::from(lhs.rows()) > SMALL_FILTER_SCAN_LIMIT
            && predicates::best_single_candidate(&left_preds, BandSide::Left).is_some()
        {
            let rows = BandAttempt::from((self.read, &mut *self.write))
                .collect_filtered_rows(BandSide::Left, &left_preds)?;
            if rows.is_empty() {
                return Ok(None);
            }
            Some(rows)
        } else {
            None
        };
        let right_indexed = if !right_preds.is_empty()
            && usize::from(rhs.rows()) > SMALL_FILTER_SCAN_LIMIT
            && predicates::best_single_candidate(&right_preds, BandSide::Right).is_some()
        {
            let rows = BandAttempt::from((self.read, &mut *self.write))
                .collect_filtered_rows(BandSide::Right, &right_preds)?;
            if rows.is_empty() {
                return Ok(None);
            }
            Some(rows)
        } else {
            None
        };
        let lhs_est = left_indexed
            .as_ref()
            .map_or_else(|| usize::from(lhs.rows()), Vec::len);
        let rhs_est = right_indexed
            .as_ref()
            .map_or_else(|| usize::from(rhs.rows()), Vec::len);
        let direction = stop_on_first.unwrap_or(if rhs_est < lhs_est {
            PairDirection::Reversed
        } else {
            PairDirection::Forward
        });
        let stop = if stop_on_first.is_some() {
            ProbeStop::StopOnFirst
        } else {
            ProbeStop::Exhaustive
        };
        Ok(Some(PreparedSides {
            left_preds,
            right_preds,
            left_indexed,
            right_indexed,
            direction,
            stop,
        }))
    }
    /// Run a two-source equijoin with filter pushdown, smaller-side driving, partner reuse,
    /// and composite local indexing when beneficial.
    pub(super) fn run_equijoin_pushed(
        self,
        split: &SplitPair<'_>,
        keys: EquijoinKeys,
        stop_on_first: Option<PairDirection>,
    ) -> Result<(), OperatorFault> {
        let Some(sides) = BandAttempt::from((self.read, &mut *self.write))
            .prepare_equijoin_sides(split, stop_on_first)?
        else {
            return Ok(());
        };
        let (
            driver_side,
            partner_side,
            driving_col,
            partner_col,
            driver_preds,
            partner_preds,
            driver_prefiltered,
            partner_prefiltered,
            order,
        ) = match sides.direction {
            PairDirection::Forward => (
                BandSide::Left,
                BandSide::Right,
                keys.left,
                keys.right,
                sides.left_preds,
                sides.right_preds,
                sides.left_indexed,
                sides.right_indexed,
                OutputOrder::Direct,
            ),
            PairDirection::Reversed => (
                BandSide::Right,
                BandSide::Left,
                keys.right,
                keys.left,
                sides.right_preds,
                sides.left_preds,
                sides.right_indexed,
                sides.left_indexed,
                if sides.stop == ProbeStop::Exhaustive {
                    OutputOrder::ReorderByLeft
                } else {
                    OutputOrder::Direct
                },
            ),
        };
        let driver = self.source(driver_side)?;
        let driver_est = driver_prefiltered
            .as_ref()
            .map_or_else(|| usize::from(driver.rows()), Vec::len);
        let non_file_pairs = predicates::non_file_equalities(&split.cross);
        let driver_checks = if driver_prefiltered.is_some() {
            FlatChecks::default()
        } else {
            self.read.compiler.compile_checks(&driver_preds)
        };
        let partner_reach = match partner_side {
            BandSide::Left => self.read.ctx.reaches[0],
            BandSide::Right => self.read.ctx.reaches[1],
        };
        let phase = self.read.ctx.phase;
        let Some(chosen) = BandAttempt::from((self.read, &mut *self.write)).choose_partner_probe(
            PartnerChoiceInput {
                direction: sides.direction,
                driver_side,
                partner_side,
                driving_col,
                partner_col,
                partner_preds: PartnerPreds::Dynamic(&partner_preds),
                partner_prefiltered,
                driver_est: Count::from(driver_est),
                non_file_pairs: &non_file_pairs,
                phase,
                partner_reach,
            },
        )?
        else {
            return Ok(());
        };
        let residual_cross = predicates::residual_cross_preds(
            &split.cross,
            keys,
            chosen.key_match,
            self.read.ctx.phase,
        );
        let plan = EquijoinPlan {
            driver_side,
            partner_side,
            driving_col,
            driver_checks,
            partner_checks: chosen.checks,
            cross_checks: self.read.compiler.compile_checks(&residual_cross),
            driver_prefiltered,
            probe: chosen.probe,
            stop: sides.stop,
            order,
        };
        BandAttempt::from(((self.read, plan), self.write)).execute_equijoin_plan()
    }
}

impl<'scan, 'cols: 'read, 'read: 'scan, S, E, F, P>
    BandAttempt<
        (
            &BandInputs<'scan, 'read, 'cols, S, P>,
            &EquijoinPlan<'_, S::Cursor<'cols>>,
        ),
        &mut BandOutput<E, F>,
    >
where
    S: TableRead + 'cols,
    P: FlatCompilerServicePort<'read, S::Cursor<'cols>>,
    E: FnMut(&Scalar, &[RowNumber]) -> Result<ScalarCell, OperatorFault> + 'scan,
    F: FnMut([RowNumber; 2], &mut E) -> Result<(), OperatorFault> + 'scan,
{
    /// Evaluate partner/cross checks and emit (or buffer) one matched `(driver, partner)` pair.
    fn accept_partner_row(
        self,
        cur: &mut [RowNumber; 2],
        p_row: RowNumber,
        matched_pairs: &mut Vec<MatchedPair>,
    ) -> Result<PartnerStep, OperatorFault> {
        let (inputs, plan) = self.read;
        super::set_side(cur, plan.partner_side, p_row);
        if (!plan.partner_checks.is_empty()
            && inputs.compiler.predicate()(&plan.partner_checks, &mut self.write.eval)
                .evaluate(cur)?
                != FlatVerdict::Holds)
            || (!plan.cross_checks.is_empty()
                && inputs.compiler.predicate()(&plan.cross_checks, &mut self.write.eval)
                    .evaluate(cur)?
                    != FlatVerdict::Holds)
        {
            return Ok(PartnerStep::Continue);
        }
        match plan.order {
            OutputOrder::ReorderByLeft => matched_pairs.push(MatchedPair {
                left: cur[0],
                right: cur[1],
            }),
            OutputOrder::Direct => (self.write.emit)(*cur, &mut self.write.eval)?,
        }
        Ok(if plan.stop == ProbeStop::StopOnFirst {
            PartnerStep::Stop
        } else {
            PartnerStep::Continue
        })
    }
    /// Walk `p_rows` for one driver row, honoring `bitmap` and `StopOnFirst` short-circuiting.
    fn emit_partner_slice(
        self,
        d_row: RowNumber,
        p_rows: &[RowNumber],
        bitmap: Option<&RowBitmap>,
        state: &mut DriverRunState,
    ) -> Result<(), OperatorFault> {
        let (inputs, plan) = self.read;
        if p_rows.is_empty() {
            return Ok(());
        }
        super::set_side(&mut state.cur, plan.driver_side, d_row);
        for &p_row in p_rows {
            if let Some(mask) = bitmap
                && bitmap_contains(mask, p_row) == RowPresence::Absent
            {
                continue;
            }
            if BandAttempt::from(((inputs, plan), &mut *self.write)).accept_partner_row(
                &mut state.cur,
                p_row,
                &mut state.matched_pairs,
            )? == PartnerStep::Stop
            {
                break;
            }
        }
        Ok(())
    }
    /// Collect surviving driver rows before building the local hash index for `ScanPartner`.
    fn collect_scan_driver_rows(
        self,
        driver_prefiltered: Option<Vec<RowNumber>>,
    ) -> Result<Vec<RowNumber>, OperatorFault> {
        let (inputs, plan) = self.read;
        let driver = BandAttempt::from((inputs, &mut *self.write)).source(plan.driver_side)?;
        if let Some(filtered) = driver_prefiltered {
            return Ok(filtered);
        }
        let rows = RowNumbers::try_from(driver.rows())?;
        if plan.driver_checks.is_empty() {
            return Ok(rows.collect());
        }
        let mut cur = [RowNumber::from(0); 2];
        let mut kept = Vec::new();
        let mut predicate = inputs.compiler.predicate()(&plan.driver_checks, &mut self.write.eval);
        for row in rows {
            super::set_side(&mut cur, plan.driver_side, row);
            if predicate.evaluate(&cur)? == FlatVerdict::Holds {
                kept.push(row);
            }
        }
        Ok(kept)
    }
}

impl<'scan, 'cols: 'read, 'read: 'scan, S, E, F, P>
    BandAttempt<
        (
            &BandInputs<'scan, 'read, 'cols, S, P>,
            &EquijoinPlan<'_, S::Cursor<'cols>>,
            &[&S::Cursor<'_>],
        ),
        &mut BandOutput<E, F>,
    >
where
    S: TableRead + 'cols,
    P: FlatCompilerServicePort<'read, S::Cursor<'cols>>,
    E: FnMut(&Scalar, &[RowNumber]) -> Result<ScalarCell, OperatorFault> + 'scan,
    F: FnMut([RowNumber; 2], &mut E) -> Result<(), OperatorFault> + 'scan,
{
    /// Stream partner rows against `driver_index` until exhausted or `ScanStep::Done`.
    fn stream_scan_partner_rows(
        self,
        partner_filtered: Option<Vec<RowNumber>>,
        driver_index: &LocalHashIndex,
        filter: ScanKeyFilter,
        state: &mut ScanPartnerState,
    ) -> Result<(), OperatorFault> {
        let (inputs, plan, partner_cols) = self.read;
        if partner_filtered.is_none()
            && !matches!(filter, ScanKeyFilter::Composite)
            && let [only_col] = partner_cols
            && let DirectSlice::Contiguous(raw_partner) = only_col.direct_slice()
        {
            let partner_len = usize::from(
                BandAttempt::from((inputs, &mut *self.write))
                    .source(plan.partner_side)?
                    .rows(),
            );
            let p_slice = raw_partner.get(..partner_len).unwrap_or(raw_partner);
            return self.stream_scan_partner_contiguous(p_slice, driver_index, filter, state);
        }
        let mut run = |write: &mut BandOutput<E, F>, p_row| {
            BandAttempt::from(((inputs, plan, partner_cols), write)).probe_streamed_partner_row(
                driver_index,
                p_row,
                state,
            )
        };
        if let Some(p_rows) = partner_filtered {
            for p_row in p_rows {
                if run(self.write, p_row)? == ScanStep::Done {
                    break;
                }
            }
        } else {
            let rows = RowNumbers::try_from(
                BandAttempt::from((inputs, &mut *self.write))
                    .source(plan.partner_side)?
                    .rows(),
            )?;
            for p_row in rows {
                if run(self.write, p_row)? == ScanStep::Done {
                    break;
                }
            }
        }
        Ok(())
    }

    /// Fast single-column contiguous partner scan using a 1-key compare or `(min, max)` + 64-bit Bloom filter.
    fn stream_scan_partner_contiguous(
        self,
        p_slice: &[CellWord],
        driver_index: &LocalHashIndex,
        filter: ScanKeyFilter,
        state: &mut ScanPartnerState,
    ) -> Result<(), OperatorFault> {
        let (inputs, plan, partner_cols) = self.read;
        match filter {
            ScanKeyFilter::Composite => Ok(()),
            ScanKeyFilter::Single { key: target, range } => {
                for (idx, &word) in p_slice.iter().enumerate() {
                    if word != target {
                        continue;
                    }
                    let p_row = RowNumber::from(
                        u32::try_from(idx).map_err(|_ovf| OperatorFault::ShapeMismatch)?,
                    );
                    if BandAttempt::from(((inputs, plan, partner_cols), &mut *self.write))
                        .accept_scan_partner_range(driver_index, range, p_row, state)?
                        == ScanStep::Done
                    {
                        break;
                    }
                }
                Ok(())
            }
            ScanKeyFilter::Multi { min, max, bloom } => {
                for (idx, &word) in p_slice.iter().enumerate() {
                    let raw = u64::from(word);
                    if raw < min || raw > max || (bloom & scan_bloom_bit(raw)) == 0 {
                        continue;
                    }
                    let Some(&range) = driver_index.runs.get(&BandKey(raw)) else {
                        continue;
                    };
                    let p_row = RowNumber::from(
                        u32::try_from(idx).map_err(|_ovf| OperatorFault::ShapeMismatch)?,
                    );
                    if BandAttempt::from(((inputs, plan, partner_cols), &mut *self.write))
                        .accept_scan_partner_range(driver_index, range, p_row, state)?
                        == ScanStep::Done
                    {
                        break;
                    }
                }
                Ok(())
            }
        }
    }

    /// Evaluate partner/cross checks for one matched `(p_row, range)` during `ScanPartner`.
    fn accept_scan_partner_range(
        self,
        driver_index: &LocalHashIndex,
        range: super::super::types::RunRange,
        p_row: RowNumber,
        state: &mut ScanPartnerState,
    ) -> Result<ScanStep, OperatorFault> {
        let (inputs, plan, _) = self.read;
        super::set_side(&mut state.cur, plan.partner_side, p_row);
        if !plan.partner_checks.is_empty()
            && inputs.compiler.predicate()(&plan.partner_checks, &mut self.write.eval)
                .evaluate(&state.cur)?
                != FlatVerdict::Holds
        {
            return Ok(ScanStep::Continue);
        }
        let start = usize::from(range.start);
        let end = usize::from(range.end);
        for pos in start..end {
            if plan.stop == ProbeStop::StopOnFirst
                && state.matched.get(pos) == Some(&DriverMatch::Matched)
            {
                continue;
            }
            let Some(&d_row) = driver_index.rows.get(pos) else {
                continue;
            };
            super::set_side(&mut state.cur, plan.driver_side, d_row);
            if !plan.cross_checks.is_empty()
                && inputs.compiler.predicate()(&plan.cross_checks, &mut self.write.eval)
                    .evaluate(&state.cur)?
                    != FlatVerdict::Holds
            {
                continue;
            }
            match plan.stop {
                ProbeStop::Exhaustive => {
                    state.matched_pairs.push(MatchedPair {
                        left: state.cur[0],
                        right: state.cur[1],
                    });
                }
                ProbeStop::StopOnFirst => {
                    if let Some(slot) = state.matched.get_mut(pos) {
                        *slot = DriverMatch::Matched;
                    }
                    state.semi_pairs.push(MatchedSemiPair {
                        driver: d_row,
                        left: state.cur[0],
                        right: state.cur[1],
                    });
                    let left = usize::from(state.remaining).saturating_sub(1);
                    state.remaining = Count::from(left);
                    if left == 0 {
                        return Ok(ScanStep::Done);
                    }
                }
            }
        }
        Ok(ScanStep::Continue)
    }

    /// Probe `driver_index` for one streamed `partner` row `p_row` and record accepted matches.
    fn probe_streamed_partner_row(
        self,
        driver_index: &LocalHashIndex,
        p_row: RowNumber,
        state: &mut ScanPartnerState,
    ) -> Result<ScanStep, OperatorFault> {
        let (_, _, partner_cols) = self.read;
        let Some(key) = super::hash_words(partner_cols.iter().map(|column| column.at(p_row)), None)
        else {
            return Ok(ScanStep::Continue);
        };
        let Some(&range) = driver_index.runs.get(&key) else {
            return Ok(ScanStep::Continue);
        };
        self.accept_scan_partner_range(driver_index, range, p_row, state)
    }
}

impl<'scan, 'cols: 'read, 'read: 'scan, S, E, F, P>
    BandAttempt<
        (
            &BandInputs<'scan, 'read, 'cols, S, P>,
            &EquijoinPlan<'_, S::Cursor<'cols>>,
            S::Cursor<'_>,
        ),
        &mut BandOutput<E, F>,
    >
where
    S: TableRead + 'cols,
    P: FlatCompilerServicePort<'read, S::Cursor<'cols>>,
    E: FnMut(&Scalar, &[RowNumber]) -> Result<ScalarCell, OperatorFault> + 'scan,
    F: FnMut([RowNumber; 2], &mut E) -> Result<(), OperatorFault> + 'scan,
{
    /// Execute linear partner scan for one driver row `d_row` with non-null `key`.
    fn probe_linear_partner(
        self,
        d_row: RowNumber,
        key: CellWord,
        partner_key: S::Cursor<'_>,
        partner_len: ryo_table::table::types::RowCount,
        filtered: Option<&[RowNumber]>,
        state: &mut DriverRunState,
    ) -> Result<(), OperatorFault> {
        let (inputs, plan, _) = self.read;
        super::set_side(&mut state.cur, plan.driver_side, d_row);
        let mut accept = |row| {
            BandAttempt::from(((inputs, plan), &mut *self.write)).accept_partner_row(
                &mut state.cur,
                row,
                &mut state.matched_pairs,
            )
        };
        if let Some(p_slice) = filtered {
            for &p_row in p_slice {
                if partner_key.at(p_row) == key && accept(p_row)? == PartnerStep::Stop {
                    break;
                }
            }
        } else if let DirectSlice::Contiguous(slice) = partner_key.direct_slice() {
            let limit = usize::from(partner_len);
            for (idx, &word) in slice.iter().take(limit).enumerate() {
                if word == key {
                    let p_row = RowNumber::from(
                        u32::try_from(idx).map_err(|_ovf| OperatorFault::ShapeMismatch)?,
                    );
                    if accept(p_row)? == PartnerStep::Stop {
                        break;
                    }
                }
            }
        } else {
            for p_row in RowNumbers::try_from(partner_len)? {
                if partner_key.at(p_row) == key && accept(p_row)? == PartnerStep::Stop {
                    break;
                }
            }
        }
        Ok(())
    }

    /// Evaluate one driver row against `plan.probe`, emitting or buffering all accepted matches.
    fn visit_equijoin_driver(
        self,
        step: DriverStep,
        partner_lookup: ColumnLookup<'_>,
        match_buf: &mut Vec<RowNumber>,
        state: &mut DriverRunState,
    ) -> Result<(), OperatorFault> {
        let (inputs, plan, driving_key) = self.read;
        let d_row = step.row;
        if step.filter == DriverFilter::CheckDriver && !plan.driver_checks.is_empty() {
            super::set_side(&mut state.cur, plan.driver_side, d_row);
            let verdict = inputs.compiler.predicate()(&plan.driver_checks, &mut self.write.eval)
                .evaluate(&state.cur)?;
            if verdict != FlatVerdict::Holds {
                return Ok(());
            }
        }
        let first_match;
        let (p_rows, bitmap) = match &plan.probe {
            PartnerProbe::LinearScan {
                partner_key,
                partner_len,
                filtered,
            } => {
                let key = driving_key.at(d_row);
                if u64::from(key) == u64::MAX {
                    return Ok(());
                }
                return self.probe_linear_partner(
                    d_row,
                    key,
                    *partner_key,
                    *partner_len,
                    filtered.as_deref(),
                    state,
                );
            }
            PartnerProbe::TableIndex {
                partner_col,
                bitmap,
                mode,
            } => {
                let key = driving_key.at(d_row);
                if u64::from(key) == u64::MAX {
                    return Ok(());
                }
                match mode {
                    TableProbeMode::BorrowRows => {
                        let rows = match partner_lookup {
                            ColumnLookup::Unavailable => {
                                let partner = BandAttempt::from((inputs, &mut *self.write))
                                    .source(plan.partner_side)?;
                                TableRead::rows_of(partner, *partner_col, key).0
                            }
                            lookup @ (ColumnLookup::Dense { .. } | ColumnLookup::Sparse(_)) => {
                                MatchedRows::from((lookup, key)).0
                            }
                        };
                        (rows, bitmap.as_ref())
                    }
                    TableProbeMode::MatchPieces => {
                        let partner = BandAttempt::from((inputs, &mut *self.write))
                            .source(plan.partner_side)?;
                        if plan.stop == ProbeStop::StopOnFirst
                            && bitmap.is_none()
                            && plan.partner_checks.is_empty()
                            && plan.cross_checks.is_empty()
                        {
                            first_match = partner.find(*partner_col, key).next();
                            (first_match.as_slice(), None)
                        } else {
                            TableRead::matching(partner, *partner_col, key, match_buf);
                            (match_buf.as_slice(), bitmap.as_ref())
                        }
                    }
                }
            }
            PartnerProbe::LocalIndex { driver_cols, index } => {
                let Some(slice) = local_rows(
                    index,
                    super::hash_words(driver_cols.iter().map(|column| column.at(d_row)), None),
                ) else {
                    return Ok(());
                };
                (slice, None)
            }
            PartnerProbe::ScanPartner { .. } => return Ok(()),
        };
        BandAttempt::from(((inputs, plan), self.write))
            .emit_partner_slice(d_row, p_rows, bitmap, state)
    }
}

impl<'scan, 'cols: 'read, 'read: 'scan, S, E, F, P>
    BandAttempt<
        (
            &BandInputs<'scan, 'read, 'cols, S, P>,
            EquijoinPlan<'_, S::Cursor<'cols>>,
        ),
        &mut BandOutput<E, F>,
    >
where
    S: TableRead + 'cols,
    P: FlatCompilerServicePort<'read, S::Cursor<'cols>>,
    E: FnMut(&Scalar, &[RowNumber]) -> Result<ScalarCell, OperatorFault> + 'scan,
    F: FnMut([RowNumber; 2], &mut E) -> Result<(), OperatorFault> + 'scan,
{
    /// Build the driver `LocalHashIndex` and deterministic single-column prefilter for `ScanPartner`.
    fn build_scan_driver_index(
        kept_rows: &[RowNumber],
        driver_cols: &[&S::Cursor<'_>],
    ) -> (LocalHashIndex, ScanKeyFilter) {
        let mut min_key = u64::MAX;
        let mut max_key = 0_u64;
        let mut bloom = 0_u64;
        let single_driver_col = match driver_cols {
            [only] => Some(*only),
            _ => None,
        };
        let driver_index = super::build_local_index(kept_rows.iter().map(|&row| {
            let key = if let Some(col) = single_driver_col {
                let raw = u64::from(col.at(row));
                if raw == u64::MAX {
                    None
                } else {
                    min_key = min_key.min(raw);
                    max_key = max_key.max(raw);
                    bloom |= scan_bloom_bit(raw);
                    Some(BandKey(raw))
                }
            } else {
                super::hash_words(driver_cols.iter().map(|column| column.at(row)), None)
            };
            key.map(|key| LocalEntry { key, row })
        }));
        let key_filter = if single_driver_col.is_some() {
            if min_key == max_key {
                driver_index.runs.get(&BandKey(min_key)).map_or(
                    ScanKeyFilter::Multi {
                        min: min_key,
                        max: max_key,
                        bloom,
                    },
                    |&range| ScanKeyFilter::Single {
                        key: CellWord::from(min_key),
                        range,
                    },
                )
            } else {
                ScanKeyFilter::Multi {
                    min: min_key,
                    max: max_key,
                    bloom,
                }
            }
        } else {
            ScanKeyFilter::Composite
        };
        (driver_index, key_filter)
    }

    /// Build a tiny `LocalHashIndex` on the surviving driver rows and stream-scan `partner` in
    /// ascending `RowNumber` order, preserving exact `Exhaustive` `(left, right)` and `StopOnFirst`
    /// ascending-driver + earliest-partner semantics while skipping `NULL` keys.
    fn execute_scan_partner(self) -> Result<(), OperatorFault> {
        let (
            inputs,
            EquijoinPlan {
                driver_side,
                partner_side,
                driving_col,
                driver_checks,
                partner_checks,
                cross_checks,
                driver_prefiltered,
                probe,
                stop,
                order,
            },
        ) = self.read;
        let PartnerProbe::ScanPartner {
            driver_cols,
            partner_cols,
            filtered: partner_filtered,
        } = probe
        else {
            return Ok(());
        };
        let scan_plan = EquijoinPlan {
            driver_side,
            partner_side,
            driving_col,
            driver_checks,
            partner_checks,
            cross_checks,
            driver_prefiltered: None,
            probe: PartnerProbe::TableIndex {
                partner_col: driving_col,
                bitmap: None,
                mode: TableProbeMode::BorrowRows,
            },
            stop,
            order,
        };
        let kept_rows = BandAttempt::from(((inputs, &scan_plan), &mut *self.write))
            .collect_scan_driver_rows(driver_prefiltered)?;
        if kept_rows.is_empty() {
            return Ok(());
        }
        let (driver_index, key_filter) = Self::build_scan_driver_index(&kept_rows, &driver_cols);
        if driver_index.rows.is_empty() {
            return Ok(());
        }
        let mut state = ScanPartnerState {
            matched: if scan_plan.stop == ProbeStop::StopOnFirst {
                vec![DriverMatch::Unmatched; driver_index.rows.len()]
            } else {
                Vec::new()
            },
            remaining: Count::from(driver_index.rows.len()),
            matched_pairs: Vec::new(),
            semi_pairs: Vec::new(),
            cur: [RowNumber::from(0); 2],
        };
        BandAttempt::from((
            (inputs, &scan_plan, partner_cols.as_slice()),
            &mut *self.write,
        ))
        .stream_scan_partner_rows(
            partner_filtered,
            &driver_index,
            key_filter,
            &mut state,
        )?;
        drop(driver_index);
        if scan_plan.stop == ProbeStop::StopOnFirst {
            state.semi_pairs.sort_unstable_by_key(|pair| pair.driver);
            for pair in state.semi_pairs {
                (self.write.emit)([pair.left, pair.right], &mut self.write.eval)?;
            }
            Ok(())
        } else {
            BandAttempt::from((inputs, self.write)).emit_reordered_pairs(state.matched_pairs)
        }
    }
}

/// Matched execution route for the zero-check contiguous `BorrowRows` equijoin fast path.
#[derive(Clone, Copy)]
enum DirectBorrowRoute {
    /// Drive from left, emit all matches directly.
    LeftExhaustive,
    /// Drive from left, stop after the first match per driver row.
    LeftStopOnFirst,
    /// Drive from right, stop after the first match per driver row.
    RightStopOnFirst,
    /// Drive from right, collect matches and reorder by `(left, right)`.
    RightReorder,
}

impl<'scan, 'cols: 'read, 'read: 'scan, S, E, F, P>
    BandAttempt<
        (
            &BandInputs<'scan, 'read, 'cols, S, P>,
            EquijoinPlan<'_, S::Cursor<'cols>>,
        ),
        &mut BandOutput<E, F>,
    >
where
    S: TableRead + 'cols,
    P: FlatCompilerServicePort<'read, S::Cursor<'cols>>,
    E: FnMut(&Scalar, &[RowNumber]) -> Result<ScalarCell, OperatorFault> + 'scan,
    F: FnMut([RowNumber; 2], &mut E) -> Result<(), OperatorFault> + 'scan,
{
    /// Execute one monomorphized zero-check contiguous driver loop against `probe`.
    fn run_direct_borrow_loop<'p, Probe>(
        self,
        route: DirectBorrowRoute,
        driver_slice: &[CellWord],
        probe: Probe,
    ) -> Result<(), OperatorFault>
    where
        Probe: Fn(CellWord) -> &'p [RowNumber],
    {
        let (inputs, _) = self.read;
        match route {
            DirectBorrowRoute::LeftExhaustive => {
                for (idx, &key) in driver_slice.iter().enumerate() {
                    if u64::from(key) == u64::MAX {
                        continue;
                    }
                    let p_rows = probe(key);
                    if p_rows.is_empty() {
                        continue;
                    }
                    let d_row = RowNumber::from(
                        u32::try_from(idx).map_err(|_ovf| OperatorFault::ShapeMismatch)?,
                    );
                    for &p_row in p_rows {
                        (self.write.emit)([d_row, p_row], &mut self.write.eval)?;
                    }
                }
                Ok(())
            }
            DirectBorrowRoute::LeftStopOnFirst => {
                for (idx, &key) in driver_slice.iter().enumerate() {
                    if u64::from(key) == u64::MAX {
                        continue;
                    }
                    if let Some(&p_row) = probe(key).first() {
                        let d_row = RowNumber::from(
                            u32::try_from(idx).map_err(|_ovf| OperatorFault::ShapeMismatch)?,
                        );
                        (self.write.emit)([d_row, p_row], &mut self.write.eval)?;
                    }
                }
                Ok(())
            }
            DirectBorrowRoute::RightStopOnFirst => {
                for (idx, &key) in driver_slice.iter().enumerate() {
                    if u64::from(key) == u64::MAX {
                        continue;
                    }
                    if let Some(&p_row) = probe(key).first() {
                        let d_row = RowNumber::from(
                            u32::try_from(idx).map_err(|_ovf| OperatorFault::ShapeMismatch)?,
                        );
                        (self.write.emit)([p_row, d_row], &mut self.write.eval)?;
                    }
                }
                Ok(())
            }
            DirectBorrowRoute::RightReorder => {
                let mut matched_pairs: Vec<MatchedPair> = Vec::new();
                for (idx, &key) in driver_slice.iter().enumerate() {
                    if u64::from(key) == u64::MAX {
                        continue;
                    }
                    let p_rows = probe(key);
                    if p_rows.is_empty() {
                        continue;
                    }
                    let d_row = RowNumber::from(
                        u32::try_from(idx).map_err(|_ovf| OperatorFault::ShapeMismatch)?,
                    );
                    for &p_row in p_rows {
                        matched_pairs.push(MatchedPair {
                            left: p_row,
                            right: d_row,
                        });
                    }
                }
                BandAttempt::from((inputs, self.write)).emit_reordered_pairs(matched_pairs)
            }
        }
    }

    /// Fast path for pure equijoins over a contiguous driver column and `TableIndex::BorrowRows`
    /// with no driver, partner, cross, or bitmap filters, hoisting index dispatch outside the loop.
    fn execute_direct_borrow_rows(
        self,
        route: DirectBorrowRoute,
        partner_col: ryo_table::table::schema::ColumnNumber,
        driver_slice: &[CellWord],
    ) -> Result<(), OperatorFault> {
        let inputs = self.read.0;
        let partner_side = self.read.1.partner_side;
        let partner = BandAttempt::from((inputs, &mut *self.write)).source(partner_side)?;
        match partner.column_lookup(partner_col) {
            ColumnLookup::Dense {
                base,
                present_buckets,
                offsets,
                rows,
                ..
            } => self.run_direct_borrow_loop(route, driver_slice, |key| {
                dense_non_null_rows(base, present_buckets, offsets, rows, key)
            }),
            ColumnLookup::Sparse(index) => {
                self.run_direct_borrow_loop(route, driver_slice, |key| {
                    MatchedRows::from((index, key)).0
                })
            }
            ColumnLookup::Unavailable => self.run_direct_borrow_loop(route, driver_slice, |key| {
                TableRead::rows_of(partner, partner_col, key).0
            }),
        }
    }

    /// Drive the chosen `EquijoinPlan` and restore `(lhs, rhs)` encounter order when reversed.
    pub(super) fn execute_equijoin_plan(self) -> Result<(), OperatorFault> {
        if matches!(self.read.1.probe, PartnerProbe::ScanPartner { .. }) {
            return self.execute_scan_partner();
        }
        let (inputs, plan) = self.read;
        let driver_prefiltered = plan.driver_prefiltered;
        let plan = EquijoinPlan {
            driver_prefiltered: None,
            ..plan
        };
        let driver = BandAttempt::from((inputs, &mut *self.write)).source(plan.driver_side)?;
        let driving_key = driver.column(plan.driving_col);
        let direct_route = match (plan.driver_side, plan.stop, plan.order) {
            (BandSide::Left, ProbeStop::Exhaustive, OutputOrder::Direct) => {
                Some(DirectBorrowRoute::LeftExhaustive)
            }
            (BandSide::Left, ProbeStop::StopOnFirst, OutputOrder::Direct) => {
                Some(DirectBorrowRoute::LeftStopOnFirst)
            }
            (BandSide::Right, ProbeStop::StopOnFirst, OutputOrder::Direct) => {
                Some(DirectBorrowRoute::RightStopOnFirst)
            }
            (BandSide::Right, ProbeStop::Exhaustive, OutputOrder::ReorderByLeft) => {
                Some(DirectBorrowRoute::RightReorder)
            }
            _ => None,
        };
        if let Some(route) = direct_route
            && driver_prefiltered.is_none()
            && plan.driver_checks.is_empty()
            && plan.partner_checks.is_empty()
            && plan.cross_checks.is_empty()
            && let PartnerProbe::TableIndex {
                partner_col,
                bitmap: None,
                mode: TableProbeMode::BorrowRows,
            } = plan.probe
            && let Some(driver_col_cursor) = inputs
                .ctx
                .columns
                .get(usize::from(predicates::side_ordinal(plan.driver_side)))
                .and_then(|cols| {
                    cols.get(usize::try_from(u32::from(plan.driving_col)).unwrap_or(usize::MAX))
                })
            && let DirectSlice::Contiguous(raw_slice) = driver_col_cursor.direct_slice()
        {
            let limit = usize::from(driver.rows());
            let driver_slice = raw_slice.get(..limit).unwrap_or(raw_slice);
            return BandAttempt::from(((inputs, plan), self.write)).execute_direct_borrow_rows(
                route,
                partner_col,
                driver_slice,
            );
        }
        let partner_lookup = match plan.probe {
            PartnerProbe::TableIndex {
                partner_col,
                mode: TableProbeMode::BorrowRows,
                ..
            } => BandAttempt::from((inputs, &mut *self.write))
                .source(plan.partner_side)?
                .column_lookup(partner_col),
            PartnerProbe::TableIndex { .. }
            | PartnerProbe::LinearScan { .. }
            | PartnerProbe::LocalIndex { .. }
            | PartnerProbe::ScanPartner { .. } => ColumnLookup::Unavailable,
        };
        let mut match_buf: Vec<RowNumber> = Vec::new();
        let mut state = DriverRunState {
            matched_pairs: Vec::new(),
            cur: [RowNumber::from(0); 2],
        };
        if let Some(filtered) = driver_prefiltered {
            for d_row in filtered {
                BandAttempt::from(((inputs, &plan, driving_key), &mut *self.write))
                    .visit_equijoin_driver(
                        DriverStep {
                            row: d_row,
                            filter: DriverFilter::AlreadyFiltered,
                        },
                        partner_lookup,
                        &mut match_buf,
                        &mut state,
                    )?;
            }
        } else {
            for d_row in RowNumbers::try_from(driver.rows())? {
                BandAttempt::from(((inputs, &plan, driving_key), &mut *self.write))
                    .visit_equijoin_driver(
                        DriverStep {
                            row: d_row,
                            filter: DriverFilter::CheckDriver,
                        },
                        partner_lookup,
                        &mut match_buf,
                        &mut state,
                    )?;
            }
        }
        BandAttempt::from((inputs, self.write)).emit_reordered_pairs(state.matched_pairs)
    }
}
