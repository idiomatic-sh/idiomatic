//! Precompiled pushed equijoin execution avoiding per-invocation AST splitting and Vec allocations.
use super::super::types::{
    BandAttempt, BandInputs, BandOutput, CompiledPreparedSides, EquijoinKeys, EquijoinPlan,
    KeyMatchKind, OrientedCompiled, OutputOrder, PartnerChoiceInput, PartnerPreds, ProbeStop,
};
use super::SMALL_FILTER_SCAN_LIMIT;
use super::predicates;
use crate::compare::schema::ScalarCell;
use crate::compare::types::Scalar;
use crate::kernels::concepts::band::schema::{BandSide, PairPhase};
use crate::kernels::concepts::flat_eval::interface::FlatCompilerServicePort;
use crate::kernels::concepts::flat_eval::schema::{
    CompiledChecksRequest, FlatChecks, SkipColumn, SkipPredicate,
};
use crate::operator_catalog::collections::operators::select::types::CompiledPairPlan;
use crate::operator_catalog::concepts::select_execution::schema::PairDirection;
use crate::operator_catalog::errors::OperatorFault;
use ryo_table::table::schema::ColumnNumber;
use ryo_table::table::types::{Count, RowNumber};
use ryo_table::table_read::interface::TableReadServicePort as TableRead;
use ryo_tree::tree_read::types::Presence;

/// Orient driver and partner specs, buckets, and pre-filtered rows for a compiled equijoin.
fn orient_compiled<'a>(
    compiled: &'a CompiledPairPlan,
    sides: CompiledPreparedSides<'a>,
    keys: EquijoinKeys,
    bucketed: [Option<ColumnNumber>; 2],
) -> OrientedCompiled<'a> {
    match sides.direction {
        PairDirection::Forward => OrientedCompiled {
            driver_side: BandSide::Left,
            partner_side: BandSide::Right,
            driving_col: keys.left,
            partner_col: keys.right,
            driver_specs: compiled.left_checks.as_ref(),
            partner_specs: compiled.right_checks.as_ref(),
            driver_bucket: bucketed[0],
            partner_bucket: bucketed[1],
            partner_candidate: sides.right_candidate,
            driver_prefiltered: sides.left_indexed,
            partner_prefiltered: sides.right_indexed,
            order: OutputOrder::Direct,
        },
        PairDirection::Reversed => OrientedCompiled {
            driver_side: BandSide::Right,
            partner_side: BandSide::Left,
            driving_col: keys.right,
            partner_col: keys.left,
            driver_specs: compiled.right_checks.as_ref(),
            partner_specs: compiled.left_checks.as_ref(),
            driver_bucket: bucketed[1],
            partner_bucket: bucketed[0],
            partner_candidate: sides.left_candidate,
            driver_prefiltered: sides.right_indexed,
            partner_prefiltered: sides.left_indexed,
            order: if sides.stop == ProbeStop::StopOnFirst {
                OutputOrder::Direct
            } else {
                OutputOrder::ReorderByLeft
            },
        },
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
    /// Pre-filter sides with preselected cached candidates and choose equijoin direction with zero AST work.
    fn prepare_equijoin_sides_compiled<'b>(
        self,
        compiled: &'b CompiledPairPlan,
        root: &Scalar,
        stop_on_first: Option<PairDirection>,
    ) -> Result<Option<CompiledPreparedSides<'b>>, OperatorFault> {
        let [lhs, rhs] = self.read.inputs.ok_or(OperatorFault::ShapeMismatch)?;
        let left_bucket = self.read.ctx.bucketed[0];
        let right_bucket = self.read.ctx.bucketed[1];
        let left_candidate = predicates::select_cached_candidate(
            compiled.left_candidate.as_ref(),
            compiled.left_alt_candidate.as_ref(),
            left_bucket,
        );
        let right_candidate = predicates::select_cached_candidate(
            compiled.right_candidate.as_ref(),
            compiled.right_alt_candidate.as_ref(),
            right_bucket,
        );
        let left_indexed =
            if left_candidate.is_some() && usize::from(lhs.rows()) > SMALL_FILTER_SCAN_LIMIT {
                let rows = BandAttempt::from((self.read, &mut *self.write))
                    .collect_filtered_rows_compiled(
                        BandSide::Left,
                        &compiled.left_checks,
                        left_bucket,
                        left_candidate,
                        root,
                    )?;
                if rows.is_empty() {
                    return Ok(None);
                }
                Some(rows)
            } else {
                None
            };
        let right_indexed =
            if right_candidate.is_some() && usize::from(rhs.rows()) > SMALL_FILTER_SCAN_LIMIT {
                let rows = BandAttempt::from((self.read, &mut *self.write))
                    .collect_filtered_rows_compiled(
                        BandSide::Right,
                        &compiled.right_checks,
                        right_bucket,
                        right_candidate,
                        root,
                    )?;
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
        Ok(Some(CompiledPreparedSides {
            left_candidate,
            right_candidate,
            left_indexed,
            right_indexed,
            direction,
            stop,
        }))
    }

    /// Execute a two-source equijoin directly from `CompiledPairPlan` with zero AST/Vec planning allocations.
    pub(super) fn run_equijoin_pushed_compiled(
        self,
        compiled: &CompiledPairPlan,
        root: &Scalar,
        keys: EquijoinKeys,
        stop_on_first: Option<PairDirection>,
    ) -> Result<(), OperatorFault> {
        let Some(sides) = BandAttempt::from((self.read, &mut *self.write))
            .prepare_equijoin_sides_compiled(compiled, root, stop_on_first)?
        else {
            return Ok(());
        };
        let (direction, stop) = (sides.direction, sides.stop);
        let oriented = orient_compiled(compiled, sides, keys, self.read.ctx.bucketed);
        let driver = self.source(oriented.driver_side)?;
        let driver_est = oriented
            .driver_prefiltered
            .as_ref()
            .map_or_else(|| usize::from(driver.rows()), Vec::len);
        let driver_checks = if oriented.driver_prefiltered.is_some() {
            FlatChecks::default()
        } else {
            self.read
                .compiler
                .bind_checks(CompiledChecksRequest::Tagged {
                    specs: oriented.driver_specs,
                    skip_bucket: SkipColumn::from(oriented.driver_bucket),
                    skip_pred: SkipPredicate::None,
                    root,
                })
        };
        let phase = self.read.ctx.phase;
        let partner_reach = match oriented.partner_side {
            BandSide::Left => self.read.ctx.reaches[0],
            BandSide::Right => self.read.ctx.reaches[1],
        };
        let Some(chosen) = BandAttempt::from((self.read, &mut *self.write)).choose_partner_probe(
            PartnerChoiceInput {
                direction,
                driver_side: oriented.driver_side,
                partner_side: oriented.partner_side,
                driving_col: oriented.driving_col,
                partner_col: oriented.partner_col,
                partner_preds: PartnerPreds::Compiled {
                    specs: oriented.partner_specs,
                    bucket: oriented.partner_bucket,
                    candidate: oriented.partner_candidate,
                    root,
                },
                partner_prefiltered: oriented.partner_prefiltered,
                driver_est: Count::from(driver_est),
                non_file_pairs: compiled.non_file_pairs.as_ref(),
                phase,
                partner_reach,
            },
        )?
        else {
            return Ok(());
        };
        let elide_primary = if chosen.key_match == KeyMatchKind::ExactSingle {
            Presence::Present
        } else {
            Presence::Absent
        };
        let elide_file = if phase == PairPhase::SingleFileClean {
            Presence::Present
        } else {
            Presence::Absent
        };
        let plan = EquijoinPlan {
            driver_side: oriented.driver_side,
            partner_side: oriented.partner_side,
            driving_col: oriented.driving_col,
            driver_checks,
            partner_checks: chosen.checks,
            cross_checks: self
                .read
                .compiler
                .bind_checks(CompiledChecksRequest::Cross {
                    specs: compiled.cross_checks.as_ref(),
                    elide_primary,
                    elide_file,
                    root,
                }),
            driver_prefiltered: oriented.driver_prefiltered,
            probe: chosen.probe,
            stop,
            order: oriented.order,
        };
        BandAttempt::from(((self.read, plan), self.write)).execute_equijoin_plan()
    }
}
