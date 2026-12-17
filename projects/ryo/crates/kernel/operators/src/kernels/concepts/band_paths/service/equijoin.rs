//! Plan and execute pushed equijoins, preserving encounter order.
use super::super::types::{
    BandAttempt, BandInputs, BandKey, BandOutput, DriverFilter, DriverMatch, DriverRunState,
    DriverStep, EquijoinKeys, EquijoinPlan, LocalEntry, LocalHashIndex, MatchedPair,
    MatchedSemiPair, OutputOrder, PartnerChoiceInput, PartnerProbe, PartnerStep, PreparedSides,
    ProbeStop, RowBitmap, RowPresence, ScanPartnerState, ScanStep, TableProbeMode,
};
use super::SMALL_FILTER_SCAN_LIMIT;
use super::predicates;
use crate::compare::schema::ScalarCell;
use crate::compare::types::Scalar;
use crate::kernels::concepts::band::schema::{BandSide, SplitPair};
use crate::kernels::concepts::flat_eval::interface::FlatCompilerServicePort;
use crate::kernels::concepts::flat_eval::schema::FlatVerdict;
use crate::kernels::concepts::flat_rows::interface::FlatRowsServicePort as _;
use crate::operator_catalog::concepts::paired_columns::schema::RowNumbers;
use crate::operator_catalog::concepts::select_execution::schema::PairDirection;
use crate::operator_catalog::errors::OperatorFault;
use ryo_table::column_read::interface::ColumnReadServicePort as _;
use ryo_table::table::types::{Count, DirectSlice, RowNumber};
use ryo_table::table_read::interface::TableReadServicePort as TableRead;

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
    BandAttempt<'_, BandInputs<'scan, 'read, 'cols, S, P>, BandOutput<E, F>>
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
            Vec::new()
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
                partner_preds: &partner_preds,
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
        self.execute_equijoin_plan(plan)
    }
    /// Evaluate partner/cross checks and emit (or buffer) one matched `(driver, partner)` pair.
    fn accept_partner_row(
        self,
        plan: &EquijoinPlan<'_, S::Cursor<'cols>>,
        cur: &mut [RowNumber; 2],
        p_row: RowNumber,
        matched_pairs: &mut Vec<MatchedPair>,
    ) -> Result<PartnerStep, OperatorFault> {
        super::set_side(cur, plan.partner_side, p_row);
        if (!plan.partner_checks.is_empty()
            && self.read.compiler.predicate()(&plan.partner_checks, &mut self.write.eval)
                .evaluate(cur)?
                != FlatVerdict::Holds)
            || (!plan.cross_checks.is_empty()
                && self.read.compiler.predicate()(&plan.cross_checks, &mut self.write.eval)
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
    /// Probe `driver_index` for one streamed `partner` row `p_row` and record accepted matches.
    fn probe_streamed_partner_row(
        self,
        plan: &EquijoinPlan<'_, S::Cursor<'cols>>,
        driver_index: &LocalHashIndex,
        partner_cols: &[&S::Cursor<'_>],
        p_row: RowNumber,
        state: &mut ScanPartnerState,
    ) -> Result<ScanStep, OperatorFault> {
        let Some(key) = super::hash_words(partner_cols.iter().map(|column| column.at(p_row)), None)
        else {
            return Ok(ScanStep::Continue);
        };
        let Some(range) = driver_index.runs.get(&key) else {
            return Ok(ScanStep::Continue);
        };
        super::set_side(&mut state.cur, plan.partner_side, p_row);
        if !plan.partner_checks.is_empty()
            && self.read.compiler.predicate()(&plan.partner_checks, &mut self.write.eval)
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
                && self.read.compiler.predicate()(&plan.cross_checks, &mut self.write.eval)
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
    /// Build a tiny `LocalHashIndex` on the surviving driver rows and stream-scan `partner` in
    /// ascending `RowNumber` order, preserving exact `Exhaustive` `(left, right)` and `StopOnFirst`
    /// ascending-driver + earliest-partner semantics while skipping `NULL` keys.
    fn execute_scan_partner(
        self,
        mut plan: EquijoinPlan<'_, S::Cursor<'cols>>,
        driver_cols: &[&S::Cursor<'_>],
        partner_cols: &[&S::Cursor<'_>],
        partner_filtered: Option<Vec<RowNumber>>,
    ) -> Result<(), OperatorFault> {
        let driver = self.source(plan.driver_side)?;
        let kept_rows = if let Some(filtered) = plan.driver_prefiltered.take() {
            filtered
        } else {
            let rows = RowNumbers::try_from(driver.rows())?;
            if plan.driver_checks.is_empty() {
                rows.collect()
            } else {
                let mut cur = [RowNumber::from(0); 2];
                let mut kept = Vec::new();
                let mut predicate =
                    self.read.compiler.predicate()(&plan.driver_checks, &mut self.write.eval);
                for row in rows {
                    super::set_side(&mut cur, plan.driver_side, row);
                    if predicate.evaluate(&cur)? == FlatVerdict::Holds {
                        kept.push(row);
                    }
                }
                kept
            }
        };
        if kept_rows.is_empty() {
            return Ok(());
        }
        let driver_index = super::build_local_index(kept_rows.iter().map(|&row| {
            super::hash_words(driver_cols.iter().map(|column| column.at(row)), None)
                .map(|key| LocalEntry { key, row })
        }));
        if driver_index.rows.is_empty() {
            return Ok(());
        }
        let mut state = ScanPartnerState {
            matched: if plan.stop == ProbeStop::StopOnFirst {
                vec![DriverMatch::Unmatched; driver_index.rows.len()]
            } else {
                Vec::new()
            },
            remaining: Count::from(driver_index.rows.len()),
            matched_pairs: Vec::new(),
            semi_pairs: Vec::new(),
            cur: [RowNumber::from(0); 2],
        };
        if let Some(p_rows) = partner_filtered {
            for p_row in p_rows {
                if BandAttempt::from((self.read, &mut *self.write)).probe_streamed_partner_row(
                    &plan,
                    &driver_index,
                    partner_cols,
                    p_row,
                    &mut state,
                )? == ScanStep::Done
                {
                    break;
                }
            }
        } else {
            for p_row in RowNumbers::try_from(self.source(plan.partner_side)?.rows())? {
                if BandAttempt::from((self.read, &mut *self.write)).probe_streamed_partner_row(
                    &plan,
                    &driver_index,
                    partner_cols,
                    p_row,
                    &mut state,
                )? == ScanStep::Done
                {
                    break;
                }
            }
        }
        drop(driver_index);
        if plan.stop == ProbeStop::StopOnFirst {
            state.semi_pairs.sort_unstable_by_key(|pair| pair.driver);
            for pair in state.semi_pairs {
                (self.write.emit)([pair.left, pair.right], &mut self.write.eval)?;
            }
            Ok(())
        } else {
            self.emit_reordered_pairs(state.matched_pairs)
        }
    }
    /// Walk `p_rows` for one driver row, honoring `bitmap` and `StopOnFirst` short-circuiting.
    fn emit_partner_slice(
        self,
        plan: &EquijoinPlan<'_, S::Cursor<'cols>>,
        d_row: RowNumber,
        p_rows: &[RowNumber],
        bitmap: Option<&RowBitmap>,
        state: &mut DriverRunState,
    ) -> Result<(), OperatorFault> {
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
            if BandAttempt::from((self.read, &mut *self.write)).accept_partner_row(
                plan,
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
    /// Evaluate one driver row against `plan.probe`, emitting or buffering all accepted matches.
    fn visit_equijoin_driver(
        self,
        plan: &EquijoinPlan<'_, S::Cursor<'cols>>,
        driving_key: S::Cursor<'_>,
        step: DriverStep,
        match_buf: &mut Vec<RowNumber>,
        state: &mut DriverRunState,
    ) -> Result<(), OperatorFault> {
        let d_row = step.row;
        if step.filter == DriverFilter::CheckDriver && !plan.driver_checks.is_empty() {
            super::set_side(&mut state.cur, plan.driver_side, d_row);
            if self.read.compiler.predicate()(&plan.driver_checks, &mut self.write.eval)
                .evaluate(&state.cur)?
                != FlatVerdict::Holds
            {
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
                super::set_side(&mut state.cur, plan.driver_side, d_row);
                let mut accept = |row| {
                    BandAttempt::from((self.read, &mut *self.write)).accept_partner_row(
                        plan,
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
                    let limit = usize::from(*partner_len);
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
                    for p_row in RowNumbers::try_from(*partner_len)? {
                        if partner_key.at(p_row) == key && accept(p_row)? == PartnerStep::Stop {
                            break;
                        }
                    }
                }
                return Ok(());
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
                let partner = self.source(plan.partner_side)?;
                match mode {
                    TableProbeMode::BorrowRows => (
                        TableRead::rows_of(partner, *partner_col, key).0,
                        bitmap.as_ref(),
                    ),
                    TableProbeMode::MatchPieces => {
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
        self.emit_partner_slice(plan, d_row, p_rows, bitmap, state)
    }
    /// Drive the chosen `EquijoinPlan` and restore `(lhs, rhs)` encounter order when reversed.
    fn execute_equijoin_plan(
        self,
        plan: EquijoinPlan<'_, S::Cursor<'cols>>,
    ) -> Result<(), OperatorFault> {
        if let PartnerProbe::ScanPartner {
            driver_cols,
            partner_cols,
            filtered,
        } = plan.probe
        {
            let scan_plan = EquijoinPlan {
                probe: PartnerProbe::TableIndex {
                    partner_col: plan.driving_col,
                    bitmap: None,
                    mode: TableProbeMode::BorrowRows,
                },
                ..plan
            };
            return self.execute_scan_partner(scan_plan, &driver_cols, &partner_cols, filtered);
        }
        let driver_prefiltered = plan.driver_prefiltered;
        let plan = EquijoinPlan {
            driver_prefiltered: None,
            ..plan
        };
        let driver = self.source(plan.driver_side)?;
        let driving_key = driver.column(plan.driving_col);
        let mut match_buf: Vec<RowNumber> = Vec::new();
        let mut state = DriverRunState {
            matched_pairs: Vec::new(),
            cur: [RowNumber::from(0); 2],
        };
        if let Some(filtered) = driver_prefiltered {
            for d_row in filtered {
                BandAttempt::from((self.read, &mut *self.write)).visit_equijoin_driver(
                    &plan,
                    driving_key,
                    DriverStep {
                        row: d_row,
                        filter: DriverFilter::AlreadyFiltered,
                    },
                    &mut match_buf,
                    &mut state,
                )?;
            }
        } else {
            for d_row in RowNumbers::try_from(driver.rows())? {
                BandAttempt::from((self.read, &mut *self.write)).visit_equijoin_driver(
                    &plan,
                    driving_key,
                    DriverStep {
                        row: d_row,
                        filter: DriverFilter::CheckDriver,
                    },
                    &mut match_buf,
                    &mut state,
                )?;
            }
        }
        self.emit_reordered_pairs(state.matched_pairs)
    }
}
