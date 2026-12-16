//! Arguments and execution kernels of the antijoin operator.
use super::types::{
    AntijoinContext, KeyEquality, KeyGroup, KeyHash, KeyMatch, KeyPair, LeftKeyEntry, PairKind,
    ProbePolicy, RightKeyEntry, ScanDecision, SelectivityRank,
};
use crate::kernels::concepts::antijoin_kernel::interface::AntijoinKernelServicePort;
use crate::kernels::concepts::band::schema::PairPhase;
use crate::operands::types::{FileDomain, StepInputs};
use crate::operator_catalog::collections::operators::antijoin::types::AntijoinShapes;
use crate::operator_catalog::concepts::column_access::interface::ColumnAccessServicePort as _;
use crate::operator_catalog::concepts::columns::interface::{
    ColumnsServicePort, RowWriteServicePort,
};
use crate::operator_catalog::concepts::columns::schema::DeclaredFieldIndices;
use crate::operator_catalog::concepts::columns::schema::{InputShapes, RowNumbers};
use crate::operator_catalog::errors::OperatorFault;
use crate::operator_catalog::types::AntijoinArguments;
use hashbrown::HashTable;
use instrumentation::Instruments as _;
use rustc_hash::{FxBuildHasher, FxHashMap, FxHasher};
use ryo_table::column_read::interface::ColumnReadServicePort as ColumnRead;
use ryo_table::stored_read::interface::StoredReadServicePort as _;
use ryo_table::table::schema::{ColumnNumber, Shape};
use ryo_table::table::types::{CellKind, CellWord, DirectSlice, KeyReach, RowCount, RowNumber};
use ryo_table::table_columns::interface::TableColumnsServicePort as _;
use ryo_table::table_read::interface::TableReadServicePort as TableRead;
use std::hash::Hasher as _;

/// The input steps read by this call, in written order.
fn inputs(arguments: &AntijoinArguments) -> StepInputs {
    StepInputs(vec![arguments.left, arguments.right])
}

/// Derive this operator’s output columns without reading any rows.
fn shape(_: &AntijoinArguments, shapes: &[&Shape]) -> Result<Shape, OperatorFault> {
    Ok(<&Shape>::try_from(InputShapes(shapes))?.clone())
}

/// Compute an order-sensitive Fx hash over two or more key columns at `row`.
#[inline]
fn composite_hash<C>(cols: &[C], row: RowNumber) -> KeyHash
where
    C: ColumnRead,
{
    let mut hasher = FxHasher::default();
    match cols {
        [first, second] => {
            hasher.write_u64(u64::from(first.at(row)));
            hasher.write_u64(u64::from(second.at(row)));
        }
        [first, second, third] => {
            hasher.write_u64(u64::from(first.at(row)));
            hasher.write_u64(u64::from(second.at(row)));
            hasher.write_u64(u64::from(third.at(row)));
        }
        other => {
            for col in other {
                hasher.write_u64(u64::from(col.at(row)));
            }
        }
    }
    KeyHash(hasher.finish())
}

/// Compare two composite keys cell-by-cell across aligned cursors.
#[inline]
fn composite_equal<L, R>(
    left: &[L],
    left_row: RowNumber,
    right: &[R],
    right_row: RowNumber,
) -> KeyEquality
where
    L: ColumnRead,
    R: ColumnRead,
{
    let equal = match (left, right) {
        ([l0, l1], [r0, r1]) => {
            l0.at(left_row) == r0.at(right_row) && l1.at(left_row) == r1.at(right_row)
        }
        ([l0, l1, l2], [r0, r1, r2]) => {
            l0.at(left_row) == r0.at(right_row)
                && l1.at(left_row) == r1.at(right_row)
                && l2.at(left_row) == r2.at(right_row)
        }
        _ => left
            .iter()
            .zip(right)
            .all(|(left_col, right_col)| left_col.at(left_row) == right_col.at(right_row)),
    };
    if equal {
        KeyEquality::Same
    } else {
        KeyEquality::Different
    }
}

/// Priority rank for choosing the primary `right.find` probe column (lower is more selective).
const fn pair_selectivity_rank(kind: PairKind, file_domain: FileDomain) -> SelectivityRank {
    match kind {
        PairKind::Same(CellKind::Node) => SelectivityRank::Node,
        PairKind::FilePair if matches!(file_domain, FileDomain::General) => {
            SelectivityRank::CrossFile
        }
        PairKind::Same(CellKind::Span) => SelectivityRank::Span,
        PairKind::Same(CellKind::Symbol | CellKind::Number) => SelectivityRank::Medium,
        PairKind::Mismatched => SelectivityRank::Mismatched,
        PairKind::Same(CellKind::Flag | CellKind::File) | PairKind::FilePair => {
            SelectivityRank::Low
        }
    }
}

/// Index the right-hand composite keys and stream the unmatched left suffix.
fn unmatched_against_right(
    left_rows: RowCount,
    right_rows: RowCount,
    lhs: &[impl ColumnRead],
    rhs: &[impl ColumnRead],
    start_row: RowNumber,
) -> Result<impl Iterator<Item = RowNumber>, OperatorFault> {
    let mut table: HashTable<RightKeyEntry> = HashTable::with_capacity(usize::from(right_rows));
    for row in RowNumbers::try_from(right_rows)? {
        let hash = composite_hash(rhs, row);
        let _entry = table
            .entry(
                hash.0,
                |entry| {
                    entry.hash == hash
                        && composite_equal(rhs, entry.row, rhs, row) == KeyEquality::Same
                },
                |entry| entry.hash.0,
            )
            .or_insert(RightKeyEntry { hash, row });
    }
    let start_idx = usize::try_from(u32::from(start_row)).unwrap_or(usize::MAX);
    Ok(RowNumbers::try_from(left_rows)?
        .skip(start_idx)
        .filter(move |&number| {
            let hash = composite_hash(lhs, number);
            table
                .find(hash.0, |entry| {
                    entry.hash == hash
                        && composite_equal(lhs, number, rhs, entry.row) == KeyEquality::Same
                })
                .is_none()
        }))
}

/// Index distinct keys from the left suffix, and stop scanning as soon as every group matched.
fn unmatched_left_groups(
    left_rows: RowCount,
    right_rows: RowCount,
    lhs: &[impl ColumnRead],
    rhs: &[impl ColumnRead],
    start_row: RowNumber,
) -> Result<impl Iterator<Item = RowNumber>, OperatorFault> {
    let start_idx = usize::try_from(u32::from(start_row)).unwrap_or(usize::MAX);
    let remaining_left = usize::from(left_rows).saturating_sub(start_idx);
    let mut table: HashTable<LeftKeyEntry> = HashTable::with_capacity(remaining_left);
    let mut row_groups: Vec<KeyGroup> = Vec::with_capacity(remaining_left);
    let mut distinct_count = 0_u32;
    for row in RowNumbers::try_from(left_rows)?.skip(start_idx) {
        let hash = composite_hash(lhs, row);
        let entry = table
            .entry(
                hash.0,
                |existing| {
                    existing.hash == hash
                        && composite_equal(lhs, existing.row, lhs, row) == KeyEquality::Same
                },
                |existing| existing.hash.0,
            )
            .or_insert_with(|| {
                let group = KeyGroup(distinct_count);
                distinct_count = distinct_count.saturating_add(1);
                LeftKeyEntry { hash, row, group }
            });
        row_groups.push(entry.get().group);
    }
    let group_total =
        usize::try_from(distinct_count).map_err(|_overflow| OperatorFault::ShapeMismatch)?;
    let mut matched = vec![KeyMatch::Unmatched; group_total];
    let mut remaining = group_total;
    for right_row in RowNumbers::try_from(right_rows)? {
        let hash = composite_hash(rhs, right_row);
        if let Some(entry) = table.find(hash.0, |existing| {
            existing.hash == hash
                && composite_equal(lhs, existing.row, rhs, right_row) == KeyEquality::Same
        }) && let Some(slot) =
            matched.get_mut(usize::try_from(entry.group.0).unwrap_or(usize::MAX))
            && *slot == KeyMatch::Unmatched
        {
            *slot = KeyMatch::Matched;
            remaining = remaining.saturating_sub(1);
            if remaining == 0 {
                break;
            }
        }
    }
    if remaining == 0 {
        row_groups.clear();
    }
    Ok(RowNumbers::try_from(left_rows)?
        .skip(start_idx)
        .zip(row_groups)
        .filter_map(move |(number, group)| {
            usize::try_from(group.0)
                .is_ok_and(|index| matched.get(index) == Some(&KeyMatch::Unmatched))
                .then_some(number)
        }))
}

/// Maximum right-side row count scanned linearly before building a postings index via `right.find`.
const SMALL_SCAN_RIGHT_LIMIT: usize = 4;

/// Maximum `left_rows * right_rows` product scanned linearly before building a postings index.
const SMALL_SCAN_PRODUCT_LIMIT: usize = 64;

/// Minimum `EveryPiece` cross-file right-side row count required to flip to build-left / scan-right.
const ASYMMETRIC_SCAN_MIN_RIGHT: usize = 4_096;

/// Stream the right column until every distinct left key is matched, including null words.
fn unmatched_single_keys(
    left_rows: RowCount,
    right_rows: RowCount,
    left_col: impl ColumnRead,
    right_col: impl ColumnRead,
) -> Result<impl Iterator<Item = RowNumber>, OperatorFault> {
    let left_len = usize::from(left_rows);
    let mut keys: FxHashMap<CellWord, KeyMatch> =
        FxHashMap::with_capacity_and_hasher(left_len, FxBuildHasher);
    for number in RowNumbers::try_from(left_rows)? {
        let _entry = keys
            .entry(left_col.at(number))
            .or_insert(KeyMatch::Unmatched);
    }
    let mut remaining = keys.len();
    for right_row in RowNumbers::try_from(right_rows)? {
        if let Some(slot) = keys.get_mut(&right_col.at(right_row))
            && *slot == KeyMatch::Unmatched
        {
            *slot = KeyMatch::Matched;
            remaining = remaining.saturating_sub(1);
            if remaining == 0 {
                break;
            }
        }
    }
    let pending = if remaining == 0 { 0 } else { left_len };
    Ok(RowNumbers::try_from(left_rows)?
        .take(pending)
        .filter(move |&number| keys.get(&left_col.at(number)) == Some(&KeyMatch::Unmatched)))
}

/// Decide whether to flip an asymmetric cross-file `EveryPiece` antijoin to build-left / scan-right.
fn scan_decision(policy: ProbePolicy, left_rows: RowCount, right_rows: RowCount) -> ScanDecision {
    let (left_len, right_len) = (usize::from(left_rows), usize::from(right_rows));
    if policy.phase == PairPhase::CrossFile
        && policy.reach == KeyReach::EveryPiece
        && right_len >= ASYMMETRIC_SCAN_MIN_RIGHT
        && left_len.saturating_mul(4) < right_len
    {
        ScanDecision::BuildLeftScanRight
    } else {
        ScanDecision::ProbeRight
    }
}

/// Classify, elide redundant single-file `File` pairs, and place the most selective key pair first.
fn order_key_pairs(
    left_ords: Vec<ColumnNumber>,
    right_ords: Vec<ColumnNumber>,
    left_shape: &Shape,
    right_shape: &Shape,
    ctx: AntijoinContext<'_>,
) -> Vec<KeyPair> {
    let (left_cols, right_cols) = (left_shape.as_ref(), right_shape.as_ref());
    let mut pairs: Vec<KeyPair> = left_ords
        .into_iter()
        .zip(right_ords)
        .enumerate()
        .map(|(idx, (lo, ro))| {
            let lk = left_cols
                .get(usize::try_from(u32::from(lo)).unwrap_or(usize::MAX))
                .map(|col| col.kind);
            let rk = right_cols
                .get(usize::try_from(u32::from(ro)).unwrap_or(usize::MAX))
                .map(|col| col.kind);
            let kind = match (lk, rk) {
                (Some(CellKind::File), Some(CellKind::File)) => PairKind::FilePair,
                (Some(l_kind), Some(r_kind)) if l_kind == r_kind => PairKind::Same(l_kind),
                _ => PairKind::Mismatched,
            };
            let reach = ctx
                .right_reaches
                .get(idx)
                .copied()
                .unwrap_or(KeyReach::EveryPiece);
            KeyPair {
                left: lo,
                right: ro,
                kind,
                reach,
            }
        })
        .collect();
    if ctx.file_domain == FileDomain::SingleFileClean
        && pairs.len() >= 2
        && pairs.iter().any(|pair| pair.kind != PairKind::FilePair)
    {
        pairs.retain(|pair| pair.kind != PairKind::FilePair);
    }
    if let Some((best_idx, _)) = pairs
        .iter()
        .enumerate()
        .min_by_key(|(_, pair)| pair_selectivity_rank(pair.kind, ctx.file_domain))
        && best_idx != 0
    {
        pairs.swap(0, best_idx);
    }
    pairs
}

item!(AntijoinItem, Antijoin, AntijoinArguments);

impl<'scan, Session> AntijoinKernelServicePort for Session
where
    Session: ColumnsServicePort<'scan, 0>,
    Session::Right: TableRead,
{
    type Arguments = AntijoinArguments;
    /// Exclude a left row when the right-hand store finds its complete key, honoring cross-file
    /// `KeyReach` metadata to flip asymmetric `EveryPiece` probes to build-left / stream-scan-right.
    fn antijoin(
        &mut self,
        arguments: &AntijoinArguments,
        shapes: AntijoinShapes<'_>,
        ctx: AntijoinContext<'_>,
    ) -> Result<(), OperatorFault> {
        self.recorder().measure(
            concat!(module_path!(), stringify!(::run_with_context)).into(),
            || {
                let io = self.active_pair();
                let left = io.left;
                let right = io.right;
                if arguments.left_on.len() != arguments.right_on.len() {
                    return Err(OperatorFault::ShapeMismatch);
                }
                let left_ords =
                    Vec::try_from(DeclaredFieldIndices(shapes.left, &arguments.left_on))?;
                let right_ords =
                    Vec::try_from(DeclaredFieldIndices(shapes.right, &arguments.right_on))?;
                if usize::from(left.rows()) == 0 {
                    return Ok(());
                }
                if usize::from(right.rows()) == 0 {
                    let output_columns = left.all_columns()?;
                    for number in RowNumbers::try_from(left.rows())? {
                        RowWriteServicePort::append(
                            io.writer,
                            &left.selected(&output_columns, number),
                        );
                    }
                    return Ok(());
                }
                if let ([left_ord], [right_ord]) = (left_ords.as_slice(), right_ords.as_slice()) {
                    let policy = ProbePolicy {
                        kind: PairKind::Mismatched,
                        reach: ctx
                            .right_reaches
                            .first()
                            .copied()
                            .unwrap_or(KeyReach::EveryPiece),
                        phase: ctx.phase,
                    };
                    return self.probe_single(*left_ord, *right_ord, policy);
                }
                let pairs = order_key_pairs(left_ords, right_ords, shapes.left, shapes.right, ctx);
                let policy = ProbePolicy {
                    kind: pairs.first().map_or(PairKind::Mismatched, |pair| pair.kind),
                    reach: pairs
                        .first()
                        .map_or(KeyReach::EveryPiece, |pair| pair.reach),
                    phase: ctx.phase,
                };
                let (ordered_left, ordered_right): (Vec<_>, Vec<_>) = pairs
                    .into_iter()
                    .map(|pair| (pair.left, pair.right))
                    .unzip();
                match (ordered_left.as_slice(), ordered_right.as_slice()) {
                    // Even when every key was elided the source width must still be addressable.
                    ([], []) => left.all_columns().map(drop),
                    ([left_col], [right_col]) => self.probe_single(*left_col, *right_col, policy),
                    _ => self.probe_multiple(&ordered_left, &ordered_right, policy),
                }
            },
        )
    }
    /// Probe one key through a tiny scan, reversed hash lookup or the right-hand index.
    fn probe_single(
        &mut self,
        left_ord: ColumnNumber,
        right_ord: ColumnNumber,
        policy: ProbePolicy,
    ) -> Result<(), OperatorFault> {
        let io = self.active_pair();
        let (left, right, writer) = (io.left, io.right, io.writer);
        let output_columns = left.all_columns()?;
        let output_columns = output_columns.as_slice();
        let left_col = left.column(left_ord);
        let (left_len, right_len) = (usize::from(left.rows()), usize::from(right.rows()));
        if right_len <= SMALL_SCAN_RIGHT_LIMIT
            || left_len.saturating_mul(right_len) <= SMALL_SCAN_PRODUCT_LIMIT
        {
            let right_col = right.column(right_ord);
            let mut tiny = [CellWord::from(u64::MAX); SMALL_SCAN_RIGHT_LIMIT];
            let contiguous = match right_col.direct_slice() {
                DirectSlice::Contiguous(slice) => Some(slice.get(..right_len).unwrap_or(slice)),
                DirectSlice::Translated if policy.phase == PairPhase::CrossFile => {
                    if right_len > SMALL_SCAN_RIGHT_LIMIT {
                        for number in RowNumbers::try_from(left.rows())? {
                            let key = left_col.at(number);
                            if !RowNumbers::try_from(right.rows())?
                                .any(|row| right_col.at(row) == key)
                            {
                                RowWriteServicePort::append(
                                    writer,
                                    &left.selected(output_columns, number),
                                );
                            }
                        }
                        return Ok(());
                    }
                    for (slot, row) in tiny.iter_mut().zip(RowNumbers::try_from(right.rows())?) {
                        *slot = right_col.at(row);
                    }
                    tiny.get(..right_len)
                }
                DirectSlice::Translated => None,
            };
            if let Some(slice) = contiguous {
                for number in RowNumbers::try_from(left.rows())? {
                    if !slice.contains(&left_col.at(number)) {
                        writer.append(&left.selected(output_columns, number));
                    }
                }
                return Ok(());
            }
        }
        if scan_decision(policy, left.rows(), right.rows()) == ScanDecision::BuildLeftScanRight {
            for number in
                unmatched_single_keys(left.rows(), right.rows(), left_col, right.column(right_ord))?
            {
                writer.append(&left.selected(output_columns, number));
            }
            return Ok(());
        }
        for number in RowNumbers::try_from(left.rows())? {
            if right.find(right_ord, left_col.at(number)).next().is_none() {
                writer.append(&left.selected(output_columns, number));
            }
        }
        Ok(())
    }
    /// Probe all keys in selectivity order, switching to a composite hash for skewed runs.
    fn probe_multiple(
        &mut self,
        ordered_left: &[ColumnNumber],
        ordered_right: &[ColumnNumber],
        policy: ProbePolicy,
    ) -> Result<(), OperatorFault> {
        const BUCKET_SKEW_LIMIT: usize = 64;
        const MIN_REMAINING_FOR_FALLBACK: usize = 16;
        const EXTRA_PROBES_LIMIT: usize = 1_024;
        let io = self.active_pair();
        let (left, right, writer) = (io.left, io.right, io.writer);
        let output_columns = left.all_columns()?;
        let output_columns = output_columns.as_slice();
        let lhs = left.cursors(ordered_left);
        let lhs = lhs.as_slice();
        let (left_len, right_len) = (usize::from(left.rows()), usize::from(right.rows()));
        let rhs = right.cursors(ordered_right);
        if (right_len <= SMALL_SCAN_RIGHT_LIMIT
            || left_len.saturating_mul(right_len) <= SMALL_SCAN_PRODUCT_LIMIT)
            && (policy.phase == PairPhase::CrossFile
                || rhs
                    .iter()
                    .all(|col| matches!(col.direct_slice(), DirectSlice::Contiguous(_))))
        {
            for number in RowNumbers::try_from(left.rows())? {
                let matched = RowNumbers::try_from(right.rows())?
                    .any(|row| composite_equal(lhs, number, &rhs, row) == KeyEquality::Same);
                if !matched {
                    writer.append(&left.selected(output_columns, number));
                }
            }
            return Ok(());
        }
        let low_card_primary = matches!(policy.kind, PairKind::Same(CellKind::Flag));
        let start_row = if scan_decision(policy, left.rows(), right.rows())
            == ScanDecision::BuildLeftScanRight
            || (low_card_primary && left_len > 32 && right_len > 32)
        {
            0_u32.into()
        } else {
            let (Some(primary_left), Some(&primary_right), Some(rest_left), Some(rest_right)) = (
                lhs.first(),
                ordered_right.first(),
                lhs.get(1..),
                rhs.get(1..),
            ) else {
                return Ok(());
            };
            let mut fallback_start: Option<RowNumber> = None;
            let mut checked = 0_usize;
            let mut extra_probes = 0_usize;
            for (idx, number) in RowNumbers::try_from(left.rows())?.enumerate() {
                let remaining_left = left_len.saturating_sub(idx);
                let mut bucket_visits = 0_usize;
                let mut skewed = false;
                let hit = right
                    .find(primary_right, primary_left.at(number))
                    .any(|right_row| {
                        bucket_visits += 1;
                        if composite_equal(rest_left, number, rest_right, right_row)
                            == KeyEquality::Same
                        {
                            true
                        } else if bucket_visits > BUCKET_SKEW_LIMIT
                            && remaining_left > MIN_REMAINING_FOR_FALLBACK
                        {
                            skewed = true;
                            true
                        } else {
                            false
                        }
                    });
                if skewed {
                    fallback_start = Some(number);
                    break;
                }
                if !hit {
                    writer.append(&left.selected(output_columns, number));
                }
                checked += 1;
                extra_probes = extra_probes.saturating_add(bucket_visits.saturating_sub(1));
                if extra_probes > EXTRA_PROBES_LIMIT
                    && extra_probes > checked.saturating_mul(4)
                    && remaining_left.saturating_sub(1) > 32
                {
                    fallback_start = Some(RowNumber::from(u32::from(number).saturating_add(1)));
                    break;
                }
            }
            let Some(start) = fallback_start else {
                return Ok(());
            };
            start
        };
        let rhs = rhs.as_slice();
        let start_idx = usize::try_from(u32::from(start_row)).unwrap_or(left_len);
        if right_len <= left_len.saturating_sub(start_idx) {
            for number in unmatched_against_right(left.rows(), right.rows(), lhs, rhs, start_row)? {
                writer.append(&left.selected(output_columns, number));
            }
        } else {
            for number in unmatched_left_groups(left.rows(), right.rows(), lhs, rhs, start_row)? {
                writer.append(&left.selected(output_columns, number));
            }
        }
        Ok(())
    }
}
