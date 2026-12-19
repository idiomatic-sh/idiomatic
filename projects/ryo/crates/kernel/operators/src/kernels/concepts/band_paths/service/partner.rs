//! Choose the partner lookup strategy and prepare its index.
use super::super::types::{
    BandAttempt, BandInputs, BandOutput, BitmapWord, BucketSkew, ChosenPartner, KeyMatchKind,
    LocalEntry, OrientedKeyColumns, PartnerChoiceInput, PartnerPreds, PartnerProbe, RowBitmap,
    TableProbeMode,
};
use super::predicates;
use crate::compare::schema::ScalarCell;
use crate::compare::types::Scalar;
use crate::kernels::concepts::band::schema::{BandSide, PairPhase};
use crate::kernels::concepts::flat_eval::interface::FlatCompilerServicePort;
use crate::kernels::concepts::flat_eval::schema::{
    CompiledChecksRequest, FlatChecks, SkipColumn, SkipPredicate,
};
use crate::operator_catalog::collections::operators::select::types::CrossEqualityKey;
use crate::operator_catalog::concepts::select_execution::schema::PairDirection;
use crate::operator_catalog::errors::OperatorFault;
use ryo_table::column_read::interface::ColumnReadServicePort as _;
use ryo_table::table::schema::ColumnNumber;
use ryo_table::table::types::{
    CellKind, CellWord, Count, DirectSlice, IndexState, KeyReach, RowCount, RowNumber,
};
use ryo_table::table_read::interface::TableReadServicePort as TableRead;

/// Maximum contiguous partner row count scanned linearly regardless of driver size.
const SMALL_PARTNER_SCAN_LIMIT: usize = 64;

/// Maximum `driver_rows * partner_rows` product scanned linearly before building a postings index.
const SMALL_PAIR_PRODUCT_LIMIT: usize = 8_192;

/// Minimum `EveryPiece` cross-file partner row count required to flip to build-small / scan-large.
const ASYMMETRIC_SCAN_MIN_PARTNER: usize = 4_096;

/// Minimum unindexed single-file partner row count eligible to flip to build-small / scan-large.
const SINGLE_FILE_SCAN_MIN_PARTNER: usize = 512;

/// Maximum driver row count eligible for single-file build-small / scan-large.
const SINGLE_FILE_SCAN_MAX_DRIVER: usize = 256;

/// Build a [`RowBitmap`] covering `rows` within a table of `total_rows`.
fn build_row_bitmap(total_rows: Count, rows: &[RowNumber]) -> RowBitmap {
    let mut words = vec![BitmapWord(0); usize::from(total_rows).div_ceil(64)];
    for &row in rows {
        let idx = usize::try_from(u32::from(row)).unwrap_or(usize::MAX);
        if let Some(word) = words.get_mut(idx / 64) {
            word.0 |= 1_u64 << (idx % 64);
        }
    }
    RowBitmap { words }
}
/// Resolve a slice of column cursors for `side` from `columns`.
fn side_cursors<'a, C>(
    columns: &'a [&'a [C]],
    side: BandSide,
    cols: &[ColumnNumber],
) -> Option<Vec<&'a C>> {
    let table = columns.get(usize::from(predicates::side_ordinal(side)))?;
    let mut out = Vec::with_capacity(cols.len());
    for &col in cols {
        let Ok(idx) = usize::try_from(u32::from(col)) else {
            return None;
        };
        out.push(table.get(idx)?);
    }
    Some(out)
}

/// Build column pairs in `(driver, partner)` orientation from `non_file_pairs`.
fn oriented_pairs(direction: PairDirection, pairs: &[CrossEqualityKey]) -> OrientedKeyColumns {
    let (driver, partner) = pairs
        .iter()
        .map(|eq| match direction {
            PairDirection::Forward => (eq.left, eq.right),
            PairDirection::Reversed => (eq.right, eq.left),
        })
        .unzip();
    OrientedKeyColumns { driver, partner }
}

/// Select `TableProbeMode` for `TableIndex`: route `FilePieces` populations through `matching`/`find`.
const fn table_probe_mode(partner_reach: KeyReach) -> TableProbeMode {
    match partner_reach {
        KeyReach::FilePieces => TableProbeMode::MatchPieces,
        KeyReach::EveryPiece => TableProbeMode::BorrowRows,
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
    /// Sample up to 8 evenly spaced rows of `partner` on `partner_col` to detect skewed buckets.
    fn partner_bucket_skew(
        &self,
        side: BandSide,
        partner_col: ColumnNumber,
        partner_total: RowCount,
    ) -> Result<BucketSkew, OperatorFault> {
        const SAMPLE_COUNT: usize = 8;
        const SKEW_BUCKET_THRESHOLD: usize = 64;
        let partner = self.source(side)?;
        let total = usize::from(partner_total);
        let cursor = partner.column(partner_col);
        let step = (total / SAMPLE_COUNT).max(1);
        for sample in 0..SAMPLE_COUNT {
            let idx = sample.saturating_mul(step);
            if idx >= total {
                break;
            }
            let Ok(row_u32) = u32::try_from(idx) else {
                break;
            };
            let key = cursor.at(RowNumber::from(row_u32));
            if key == CellWord::from(u64::MAX) {
                continue;
            }
            if partner
                .find(partner_col, key)
                .nth(SKEW_BUCKET_THRESHOLD)
                .is_some()
            {
                return Ok(BucketSkew::Skewed);
            }
        }
        Ok(BucketSkew::Selective)
    }

    /// Return a contiguous partner cursor when linear scanning beats building a postings index.
    fn linear_partner_cursor(
        &self,
        partner_side: BandSide,
        partner_col: ColumnNumber,
        partner_count: Count,
        driver_est: Count,
        phase: PairPhase,
    ) -> Option<S::Cursor<'cols>> {
        let partner_len = usize::from(partner_count);
        let driver_len = usize::from(driver_est);
        if partner_len > SMALL_PARTNER_SCAN_LIMIT
            && driver_len.saturating_mul(partner_len) > SMALL_PAIR_PRODUCT_LIMIT
        {
            return None;
        }
        let source = self
            .read
            .ctx
            .columns
            .get(usize::from(predicates::side_ordinal(partner_side)))?;
        let Ok(offset) = usize::try_from(u32::from(partner_col)) else {
            return None;
        };
        let partner_key = source.get(offset)?;
        (phase == PairPhase::CrossFile
            || matches!(partner_key.direct_slice(), DirectSlice::Contiguous(_)))
        .then_some(*partner_key)
    }

    /// Compile or bind partner single-source predicates into stack-inline `FlatChecks`.
    fn compile_partner_checks<'a>(
        &self,
        preds: PartnerPreds<'a, '_>,
    ) -> FlatChecks<'a, S::Cursor<'cols>>
    where
        'read: 'a,
    {
        match preds {
            PartnerPreds::Dynamic(slice) => self.read.compiler.compile_checks(slice),
            PartnerPreds::Compiled {
                specs,
                bucket,
                root,
                ..
            } => self
                .read
                .compiler
                .bind_checks(CompiledChecksRequest::Tagged {
                    specs,
                    skip_bucket: SkipColumn::from(bucket),
                    skip_pred: SkipPredicate::None,
                    root,
                }),
        }
    }

    /// Collect filtered partner rows according to either dynamic or precompiled partner predicates.
    fn collect_partner_rows(
        self,
        side: BandSide,
        preds: PartnerPreds<'_, '_>,
    ) -> Result<Vec<RowNumber>, OperatorFault> {
        match preds {
            PartnerPreds::Dynamic(slice) => self.collect_filtered_rows(side, slice),
            PartnerPreds::Compiled {
                specs,
                bucket,
                candidate,
                root,
            } => self.collect_filtered_rows_compiled(side, specs, bucket, candidate, root),
        }
    }

    /// Build a `PartnerProbe::ScanPartner` choice when an asymmetric cross-file `EveryPiece` join
    /// should index the smaller driver side and stream-scan `partner` sequentially instead of building
    /// a whole-table `ColumnIndex` on `partner`.
    fn maybe_scan_partner<'a>(
        &self,
        input: &PartnerChoiceInput<'a, '_>,
        effective_partner_len: Count,
        filtered: Option<Vec<RowNumber>>,
        checks: FlatChecks<'a, S::Cursor<'cols>>,
    ) -> Option<ChosenPartner<'a, S::Cursor<'cols>>>
    where
        'scan: 'a,
    {
        let partner_len = usize::from(effective_partner_len);
        let driver_len = usize::from(input.driver_est);
        let eligible = match input.phase {
            PairPhase::CrossFile => {
                input.partner_reach == KeyReach::EveryPiece
                    && partner_len >= ASYMMETRIC_SCAN_MIN_PARTNER
                    && driver_len.saturating_mul(4) < partner_len
            }
            PairPhase::SingleFile | PairPhase::SingleFileClean => {
                partner_len >= SINGLE_FILE_SCAN_MIN_PARTNER
                    && driver_len <= SINGLE_FILE_SCAN_MAX_DRIVER
                    && driver_len.saturating_mul(8) < partner_len
                    && self.source(input.partner_side).is_ok_and(|partner| {
                        partner.index_state(input.partner_col) == IndexState::Unindexed
                    })
            }
        };
        if !eligible {
            return None;
        }
        let key_cols = if input.non_file_pairs.len() >= 2 {
            oriented_pairs(input.direction, input.non_file_pairs)
        } else {
            OrientedKeyColumns {
                driver: vec![input.driving_col],
                partner: vec![input.partner_col],
            }
        };
        let d_cols = side_cursors(self.read.ctx.columns, input.driver_side, &key_cols.driver)?;
        let p_cols = side_cursors(self.read.ctx.columns, input.partner_side, &key_cols.partner)?;
        let key_match = if d_cols.len() == 1 {
            KeyMatchKind::ExactSingle
        } else {
            KeyMatchKind::HashedComposite
        };
        Some(ChosenPartner {
            probe: PartnerProbe::ScanPartner {
                driver_cols: d_cols,
                partner_cols: p_cols,
                filtered,
            },
            checks,
            key_match,
        })
    }

    /// Choose the partner lookup strategy when `p_rows` already prefiltered the partner table.
    fn choose_prefiltered_partner<'a>(
        &self,
        input: &PartnerChoiceInput<'a, '_>,
        p_rows: Vec<RowNumber>,
        partner_rows: RowCount,
    ) -> ChosenPartner<'a, S::Cursor<'cols>>
    where
        'scan: 'a,
    {
        let partner_total = usize::from(partner_rows);
        let p_len = p_rows.len();
        if let Some(partner_key) = self.linear_partner_cursor(
            input.partner_side,
            input.partner_col,
            Count::from(p_len),
            input.driver_est,
            input.phase,
        ) {
            return ChosenPartner {
                probe: PartnerProbe::LinearScan {
                    partner_key,
                    partner_len: partner_rows,
                    filtered: Some(p_rows),
                },
                checks: FlatChecks::default(),
                key_match: KeyMatchKind::ExactSingle,
            };
        }
        if p_len.saturating_mul(2) <= partner_total {
            let key_cols = if input.non_file_pairs.len() >= 2 {
                oriented_pairs(input.direction, input.non_file_pairs)
            } else {
                OrientedKeyColumns {
                    driver: vec![input.driving_col],
                    partner: vec![input.partner_col],
                }
            };
            if let (Some(d_cols), Some(p_cols)) = (
                side_cursors(self.read.ctx.columns, input.driver_side, &key_cols.driver),
                side_cursors(self.read.ctx.columns, input.partner_side, &key_cols.partner),
            ) {
                let key_match = if d_cols.len() == 1 {
                    KeyMatchKind::ExactSingle
                } else {
                    KeyMatchKind::HashedComposite
                };
                let index = super::build_local_index(p_rows.iter().map(|&row| {
                    super::hash_words(p_cols.iter().map(|column| column.at(row)), None)
                        .map(|key| LocalEntry { key, row })
                }));
                return ChosenPartner {
                    probe: PartnerProbe::LocalIndex {
                        driver_cols: d_cols,
                        index,
                    },
                    checks: FlatChecks::default(),
                    key_match,
                };
            }
        }
        if let Some(scan) = self.maybe_scan_partner(
            input,
            Count::from(p_len),
            Some(p_rows.clone()),
            FlatChecks::default(),
        ) {
            return scan;
        }
        let bitmap = build_row_bitmap(Count::from(partner_total), &p_rows);
        ChosenPartner {
            probe: PartnerProbe::TableIndex {
                partner_col: input.partner_col,
                bitmap: Some(bitmap),
                mode: table_probe_mode(input.partner_reach),
            },
            checks: FlatChecks::default(),
            key_match: KeyMatchKind::ExactSingle,
        }
    }

    /// Select the partner lookup strategy (`LinearScan`, `LocalIndex`, `TableIndex` with bitmap, or plain `TableIndex`).
    pub(super) fn choose_partner_probe<'a>(
        self,
        input: PartnerChoiceInput<'a, '_>,
    ) -> Result<Option<ChosenPartner<'a, S::Cursor<'cols>>>, OperatorFault>
    where
        'scan: 'a,
    {
        let columns = self.read.ctx.columns;
        let partner = self.source(input.partner_side)?;
        let partner_rows = partner.rows();
        let partner_total = usize::from(partner_rows);
        let driver_est = usize::from(input.driver_est);
        if driver_est == 0 || partner_total == 0 {
            return Ok(None);
        }
        if let Some(p_rows) = input.partner_prefiltered {
            let meta = PartnerChoiceInput {
                partner_prefiltered: None,
                ..input
            };
            return Ok(Some(self.choose_prefiltered_partner(
                &meta,
                p_rows,
                partner_rows,
            )));
        }
        if let Some(partner_key) = self.linear_partner_cursor(
            input.partner_side,
            input.partner_col,
            Count::from(partner_total),
            input.driver_est,
            input.phase,
        ) {
            return Ok(Some(ChosenPartner {
                probe: PartnerProbe::LinearScan {
                    partner_key,
                    partner_len: partner_rows,
                    filtered: None,
                },
                checks: self.compile_partner_checks(input.partner_preds),
                key_match: KeyMatchKind::ExactSingle,
            }));
        }
        if let Some(scan) = self.maybe_scan_partner(
            &input,
            Count::from(partner_total),
            None,
            self.compile_partner_checks(input.partner_preds),
        ) {
            return Ok(Some(scan));
        }
        let has_high_card_key = input
            .non_file_pairs
            .iter()
            .any(|eq| matches!(eq.kind, CellKind::Node | CellKind::Span));
        let composite_worthwhile = !has_high_card_key
            || (partner_total >= 1_024
                && usize::from(input.driver_est) >= 512
                && self.partner_bucket_skew(
                    input.partner_side,
                    input.partner_col,
                    partner_rows,
                )? == BucketSkew::Skewed);
        if input.non_file_pairs.len() >= 2
            && composite_worthwhile
            && partner_total > 0
            && usize::from(input.driver_est).saturating_mul(4) >= partner_total
        {
            let p_rows = BandAttempt::from((self.read, &mut *self.write))
                .collect_partner_rows(input.partner_side, input.partner_preds)?;
            if p_rows.is_empty() {
                return Ok(None);
            }
            let key_cols = oriented_pairs(input.direction, input.non_file_pairs);
            if let (Some(d_cols), Some(p_cols)) = (
                side_cursors(columns, input.driver_side, &key_cols.driver),
                side_cursors(columns, input.partner_side, &key_cols.partner),
            ) {
                let index = super::build_local_index(p_rows.iter().map(|&row| {
                    super::hash_words(p_cols.iter().map(|column| column.at(row)), None)
                        .map(|key| LocalEntry { key, row })
                }));
                return Ok(Some(ChosenPartner {
                    probe: PartnerProbe::LocalIndex {
                        driver_cols: d_cols,
                        index,
                    },
                    checks: FlatChecks::default(),
                    key_match: KeyMatchKind::HashedComposite,
                }));
            }
        }
        Ok(Some(ChosenPartner {
            probe: PartnerProbe::TableIndex {
                partner_col: input.partner_col,
                bitmap: None,
                mode: table_probe_mode(input.partner_reach),
            },
            checks: self.compile_partner_checks(input.partner_preds),
            key_match: KeyMatchKind::ExactSingle,
        }))
    }
}
