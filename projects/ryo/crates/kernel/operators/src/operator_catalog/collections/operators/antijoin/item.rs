//! Arguments and execution kernels of the antijoin operator.
use super::types::{
    AntijoinContext, KeyEquality, KeyGroup, KeyHash, KeyMatch, KeyPair, LeftKeyEntry, PairKind,
    ProbePolicy, RightKeyEntry, ScanDecision, SelectivityRank,
};
use crate::kernels::concepts::band::schema::PairPhase;
use crate::operator_catalog::collections::operators::interface::AntijoinKernel;
use crate::operator_catalog::concepts::arguments::types::{FileDomain, StepInputs};
use crate::operator_catalog::concepts::columns::interface::RowWrite;
use crate::operator_catalog::concepts::input_shapes::interface::InputShapes as _;
use crate::operator_catalog::concepts::observation::interface::OperationInstruments;
use crate::operator_catalog::concepts::read_columns::interface::ReadColumns as _;
use crate::operator_catalog::concepts::row_numbers::interface::RowNumbers as _;
use crate::operator_catalog::concepts::shape_columns::interface::ShapeColumns as _;
use crate::operator_catalog::concepts::write_projection::interface::WriteProjection as _;
use crate::operator_catalog::errors::OperatorFault;
use crate::prepare::concepts::steps::types::StepNumber;
use instrumentation::Instruments as _;
use ryo_table::{
    CellKind, CellWord, ColumnName, ColumnNumber, ColumnRead, DirectSlice, KeyReach, RowCount,
    RowHit, RowNumber, Shape, TableColumns, TableRead, table::service::columns,
};

/// `antijoin`: the rows of the left input whose key no row of the right input has.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct AntijoinArguments {
    /// The rows kept.
    pub left: StepNumber,
    /// The rows that remove them.
    pub right: StepNumber,
    /// The left key's columns.
    pub left_on: Vec<ColumnName>,
    /// The right key's columns, in the same order.
    pub right_on: Vec<ColumnName>,
}

/// The input steps read by this call, in written order.
fn inputs(arguments: &AntijoinArguments) -> StepInputs {
    StepInputs(vec![arguments.left, arguments.right])
}

/// Derive this operator’s output columns without reading any rows.
fn shape(_: &AntijoinArguments, shapes: &[&Shape]) -> Result<Shape, OperatorFault> {
    Ok(shapes.primary()?.clone())
}

/// Compute an order-sensitive Fx hash over two or more key columns at `row`.
#[inline]
fn composite_hash<C>(cols: &[C], row: RowNumber) -> KeyHash
where
    C: ColumnRead,
{
    use std::hash::Hasher as _;
    let mut hasher = rustc_hash::FxHasher::default();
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

/// Index the right-hand composite keys and emit every non-matching left-hand row from `start_row`.
fn run_composite_right_indexed_from<L, R>(
    left: &L,
    right: &R,
    lhs: &[L::Cursor<'_>],
    rhs: &[R::Cursor<'_>],
    output_columns: &[L::Cursor<'_>],
    start_row: RowNumber,
    writer: &mut impl RowWrite,
) -> Result<(), OperatorFault>
where
    L: TableColumns,
    R: TableColumns,
{
    let mut table: hashbrown::HashTable<RightKeyEntry> =
        hashbrown::HashTable::with_capacity(usize::from(right.rows()));
    for row in right.rows().row_numbers()? {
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
    for number in left.rows().row_numbers()?.skip(start_idx) {
        let hash = composite_hash(lhs, number);
        let hit = table
            .find(hash.0, |entry| {
                entry.hash == hash
                    && composite_equal(lhs, number, rhs, entry.row) == KeyEquality::Same
            })
            .is_some();
        if !hit {
            writer.selected(left, output_columns, number);
        }
    }
    Ok(())
}

/// Index the smaller remaining left-hand composite keys from `start_row`, scan right with early exit, and emit unmatched rows.
fn run_composite_left_indexed_from<L, R>(
    left: &L,
    right: &R,
    lhs: &[L::Cursor<'_>],
    rhs: &[R::Cursor<'_>],
    output_columns: &[L::Cursor<'_>],
    start_row: RowNumber,
    writer: &mut impl RowWrite,
) -> Result<(), OperatorFault>
where
    L: TableColumns,
    R: TableColumns,
{
    let start_idx = usize::try_from(u32::from(start_row)).unwrap_or(usize::MAX);
    let remaining_left = usize::from(left.rows()).saturating_sub(start_idx);
    if remaining_left == 0 {
        return Ok(());
    }
    let mut table: hashbrown::HashTable<LeftKeyEntry> =
        hashbrown::HashTable::with_capacity(remaining_left);
    let mut row_groups: Vec<KeyGroup> = Vec::with_capacity(remaining_left);
    let mut distinct_count = 0_u32;
    for row in left.rows().row_numbers()?.skip(start_idx) {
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
    let group_total = usize::try_from(distinct_count).unwrap_or(0_usize);
    let mut matched = vec![KeyMatch::Unmatched; group_total];
    let mut remaining = group_total;
    for right_row in right.rows().row_numbers()? {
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
        return Ok(());
    }
    for (number, &group) in left.rows().row_numbers()?.skip(start_idx).zip(&row_groups) {
        if matched.get(usize::try_from(group.0).unwrap_or(usize::MAX)) == Some(&KeyMatch::Unmatched)
        {
            writer.selected(left, output_columns, number);
        }
    }
    Ok(())
}

/// Dispatch the remaining left rows from `start_row` to the smaller-side composite hash table.
fn run_composite_from<L, R>(
    left: &L,
    right: &R,
    lhs: &[L::Cursor<'_>],
    rhs: &[R::Cursor<'_>],
    output_columns: &[L::Cursor<'_>],
    start_row: RowNumber,
    writer: &mut impl RowWrite,
) -> Result<(), OperatorFault>
where
    L: TableColumns,
    R: TableColumns,
{
    let (left_len, right_len) = (usize::from(left.rows()), usize::from(right.rows()));
    let start_idx = usize::try_from(u32::from(start_row)).unwrap_or(left_len);
    if right_len <= left_len.saturating_sub(start_idx) {
        run_composite_right_indexed_from(left, right, lhs, rhs, output_columns, start_row, writer)
    } else {
        run_composite_left_indexed_from(left, right, lhs, rhs, output_columns, start_row, writer)
    }
}

/// Maximum right-side row count scanned linearly before building a postings index via `right.find`.
const SMALL_SCAN_RIGHT_LIMIT: usize = 4;

/// Maximum `left_rows * right_rows` product scanned linearly before building a postings index.
const SMALL_SCAN_PRODUCT_LIMIT: usize = 64;

/// Minimum `EveryPiece` cross-file right-side row count required to flip to build-left / scan-right.
const ASYMMETRIC_SCAN_MIN_RIGHT: usize = 4_096;

/// Index the smaller left-hand single key, stream-scan `right` with early exit, and emit unmatched
/// left rows in original ascending order (preserving `u64::MAX == u64::MAX`).
fn run_single_key_left_indexed<L, R>(
    left: &L,
    right: &R,
    left_col: L::Cursor<'_>,
    right_ord: ColumnNumber,
    output_columns: &[L::Cursor<'_>],
    writer: &mut impl RowWrite,
) -> Result<(), OperatorFault>
where
    L: TableColumns,
    R: TableColumns,
{
    let left_len = usize::from(left.rows());
    let mut keys: rustc_hash::FxHashMap<CellWord, KeyMatch> =
        rustc_hash::FxHashMap::with_capacity_and_hasher(left_len, rustc_hash::FxBuildHasher);
    for number in left.rows().row_numbers()? {
        let _entry = keys
            .entry(left_col.at(number))
            .or_insert(KeyMatch::Unmatched);
    }
    let (mut remaining, right_col) = (keys.len(), right.column(right_ord));
    if remaining == 0 {
        return Ok(());
    }
    for right_row in right.rows().row_numbers()? {
        if let Some(slot) = keys.get_mut(&right_col.at(right_row))
            && *slot == KeyMatch::Unmatched
        {
            *slot = KeyMatch::Matched;
            remaining = remaining.saturating_sub(1);
            if remaining == 0 {
                return Ok(());
            }
        }
    }
    for number in left.rows().row_numbers()? {
        if keys.get(&left_col.at(number)) == Some(&KeyMatch::Unmatched) {
            writer.selected(left, output_columns, number);
        }
    }
    Ok(())
}

/// Linearly scan a tiny translated right-hand single-key cursor without materializing or indexing.
fn run_single_key_linear_cursor<L, R>(
    left: &L,
    right: &R,
    left_col: L::Cursor<'_>,
    right_col: R::Cursor<'_>,
    output_columns: &[L::Cursor<'_>],
    writer: &mut impl RowWrite,
) -> Result<(), OperatorFault>
where
    L: TableColumns,
    R: TableColumns,
{
    let right_len = usize::from(right.rows());
    if right_len <= SMALL_SCAN_RIGHT_LIMIT {
        let mut tiny = [CellWord::from(u64::MAX); SMALL_SCAN_RIGHT_LIMIT];
        for (slot, right_row) in tiny.iter_mut().zip(right.rows().row_numbers()?) {
            *slot = right_col.at(right_row);
        }
        return run_single_key_linear(
            left,
            left_col,
            tiny.get(..right_len).unwrap_or(&tiny),
            output_columns,
            writer,
        );
    }
    for number in left.rows().row_numbers()? {
        let key = left_col.at(number);
        let mut matched = false;
        for right_row in right.rows().row_numbers()? {
            if right_col.at(right_row) == key {
                matched = true;
                break;
            }
        }
        if !matched {
            writer.selected(left, output_columns, number);
        }
    }
    Ok(())
}

/// Linearly scan a tiny contiguous right-hand single-key slice without building a postings index.
fn run_single_key_linear<L>(
    left: &L,
    left_col: L::Cursor<'_>,
    right_slice: &[CellWord],
    output_columns: &[L::Cursor<'_>],
    writer: &mut impl RowWrite,
) -> Result<(), OperatorFault>
where
    L: TableColumns,
{
    for number in left.rows().row_numbers()? {
        if !right_slice.contains(&left_col.at(number)) {
            writer.selected(left, output_columns, number);
        }
    }
    Ok(())
}

/// Linearly scan a tiny right-hand multi-key table without building a postings index or hash table.
fn run_multi_key_linear<L, R>(
    left: &L,
    right: &R,
    lhs: &[L::Cursor<'_>],
    rhs: &[R::Cursor<'_>],
    output_columns: &[L::Cursor<'_>],
    writer: &mut impl RowWrite,
) -> Result<(), OperatorFault>
where
    L: TableColumns,
    R: TableColumns,
{
    for number in left.rows().row_numbers()? {
        let mut matched = false;
        for right_row in right.rows().row_numbers()? {
            if composite_equal(lhs, number, rhs, right_row) == KeyEquality::Same {
                matched = true;
                break;
            }
        }
        if !matched {
            writer.selected(left, output_columns, number);
        }
    }
    Ok(())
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

/// Probe `right.find` on the most selective column first, switching seamlessly to composite hash
/// on skewed buckets or asymmetric cross-file `EveryPiece` populations.
fn run_multi_key_probe<L, R>(
    left: &L,
    right: &R,
    policy: ProbePolicy,
    ordered_right: &[ColumnNumber],
    lhs: &[L::Cursor<'_>],
    output_columns: &[L::Cursor<'_>],
    writer: &mut impl RowWrite,
) -> Result<(), OperatorFault>
where
    L: TableColumns,
    R: TableRead,
{
    const BUCKET_SKEW_LIMIT: usize = 64;
    const MIN_REMAINING_FOR_FALLBACK: usize = 16;
    const EXTRA_PROBES_LIMIT: usize = 1_024;
    let (left_len, right_len) = (usize::from(left.rows()), usize::from(right.rows()));
    let rhs = right.cursors(ordered_right);
    if (right_len <= SMALL_SCAN_RIGHT_LIMIT
        || left_len.saturating_mul(right_len) <= SMALL_SCAN_PRODUCT_LIMIT)
        && (policy.phase == PairPhase::CrossFile
            || rhs
                .iter()
                .all(|col| matches!(col.direct_slice(), DirectSlice::Contiguous(_))))
    {
        return run_multi_key_linear(left, right, lhs, &rhs, output_columns, writer);
    }
    if scan_decision(policy, left.rows(), right.rows()) == ScanDecision::BuildLeftScanRight {
        return run_composite_left_indexed_from(
            left,
            right,
            lhs,
            &rhs,
            output_columns,
            0_u32.into(),
            writer,
        );
    }
    let low_card_primary = matches!(policy.kind, PairKind::Same(CellKind::Flag));
    if low_card_primary && left_len > 32 && right_len > 32 {
        return run_composite_from(left, right, lhs, &rhs, output_columns, 0_u32.into(), writer);
    }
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
    for (idx, number) in left.rows().row_numbers()?.enumerate() {
        let remaining_left = left_len.saturating_sub(idx);
        let mut bucket_visits = 0_usize;
        let mut skewed = false;
        let hit = right.find(primary_right, primary_left.at(number), |right_row| {
            bucket_visits += 1;
            if composite_equal(rest_left, number, rest_right, right_row) == KeyEquality::Same {
                RowHit::Hit
            } else if bucket_visits > BUCKET_SKEW_LIMIT
                && remaining_left > MIN_REMAINING_FOR_FALLBACK
            {
                skewed = true;
                RowHit::Hit
            } else {
                RowHit::Miss
            }
        });
        if skewed {
            fallback_start = Some(number);
            break;
        }
        if hit != RowHit::Hit {
            writer.selected(left, output_columns, number);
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
    if let Some(start_row) = fallback_start {
        run_composite_from(left, right, lhs, &rhs, output_columns, start_row, writer)?;
    }
    Ok(())
}

/// Execute a single-key antijoin using tiny-table linear scan, build-left/scan-right for
/// asymmetric cross-file `EveryPiece` probes, or `right.find`.
fn run_single_key<L, R>(
    left: &L,
    right: &R,
    left_col: L::Cursor<'_>,
    right_ord: ColumnNumber,
    policy: ProbePolicy,
    output_columns: &[L::Cursor<'_>],
    writer: &mut impl RowWrite,
) -> Result<(), OperatorFault>
where
    L: TableColumns,
    R: TableRead,
{
    let (left_len, right_len) = (usize::from(left.rows()), usize::from(right.rows()));
    if right_len <= SMALL_SCAN_RIGHT_LIMIT
        || left_len.saturating_mul(right_len) <= SMALL_SCAN_PRODUCT_LIMIT
    {
        let right_col = right.column(right_ord);
        match right_col.direct_slice() {
            DirectSlice::Contiguous(slice) => {
                let right_slice = slice.get(..right_len).unwrap_or(slice);
                return run_single_key_linear(left, left_col, right_slice, output_columns, writer);
            }
            DirectSlice::Translated if policy.phase == PairPhase::CrossFile => {
                return run_single_key_linear_cursor(
                    left,
                    right,
                    left_col,
                    right_col,
                    output_columns,
                    writer,
                );
            }
            DirectSlice::Translated => {}
        }
    }
    if scan_decision(policy, left.rows(), right.rows()) == ScanDecision::BuildLeftScanRight {
        return run_single_key_left_indexed(
            left,
            right,
            left_col,
            right_ord,
            output_columns,
            writer,
        );
    }
    for number in left.rows().row_numbers()? {
        if right.find(right_ord, left_col.at(number), |_| RowHit::Hit) != RowHit::Hit {
            writer.selected(left, output_columns, number);
        }
    }
    Ok(())
}

/// Classify, elide redundant single-file `File` pairs, and place the most selective key pair first.
fn order_key_pairs(
    left_ords: Vec<ColumnNumber>,
    right_ords: Vec<ColumnNumber>,
    left_shape: &Shape,
    right_shape: &Shape,
    ctx: AntijoinContext<'_>,
) -> Vec<KeyPair> {
    let (left_cols, right_cols) = (columns(left_shape), columns(right_shape));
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

item!(Antijoin, AntijoinArguments);

impl<Owner: OperationInstruments> AntijoinKernel for Owner {
    type Arguments = AntijoinArguments;
    /// Exclude a left row when the right-hand store finds its complete key.
    fn antijoin(
        &self,
        arguments: &AntijoinArguments,
        left: &impl TableColumns,
        right: &impl TableRead,
        left_shape: &Shape,
        right_shape: &Shape,
        writer: &mut impl RowWrite,
    ) -> Result<(), OperatorFault> {
        self.antijoin_with_elision(
            arguments,
            left,
            right,
            crate::operator_catalog::collections::operators::antijoin::types::AntijoinShapes {
                left: left_shape,
                right: right_shape,
            },
            FileDomain::General,
            writer,
        )
    }
    /// Exclude a left row when the right-hand store finds its complete key, with optional `File` elision.
    fn antijoin_with_elision(
        &self,
        arguments: &AntijoinArguments,
        left: &impl TableColumns,
        right: &impl TableRead,
        shapes: crate::operator_catalog::collections::operators::antijoin::types::AntijoinShapes<
            '_,
        >,
        file_domain: FileDomain,
        writer: &mut impl RowWrite,
    ) -> Result<(), OperatorFault> {
        let phase = match file_domain {
            FileDomain::SingleFileClean => PairPhase::SingleFileClean,
            FileDomain::General => PairPhase::SingleFile,
        };
        self.antijoin_with_context(
            arguments,
            left,
            right,
            shapes,
            AntijoinContext {
                file_domain,
                phase,
                right_reaches: &[],
            },
            writer,
        )
    }
    /// Exclude a left row when the right-hand store finds its complete key, honoring cross-file
    /// `KeyReach` metadata to flip asymmetric `EveryPiece` probes to build-left / stream-scan-right.
    fn antijoin_with_context(
        &self,
        arguments: &AntijoinArguments,
        left: &impl TableColumns,
        right: &impl TableRead,
        shapes: crate::operator_catalog::collections::operators::antijoin::types::AntijoinShapes<
            '_,
        >,
        ctx: AntijoinContext<'_>,
        writer: &mut impl RowWrite,
    ) -> Result<(), OperatorFault> {
        self.operation_observer().measure(
            concat!(module_path!(), stringify!(::run_with_context)).into(),
            || {
                if arguments.left_on.len() != arguments.right_on.len() {
                    return Err(OperatorFault::ShapeMismatch);
                }
                let left_ords = shapes.left.ordinals(&arguments.left_on)?;
                let right_ords = shapes.right.ordinals(&arguments.right_on)?;
                if usize::from(left.rows()) == 0 {
                    return Ok(());
                }
                let output_columns = left.all_columns()?;
                if usize::from(right.rows()) == 0 {
                    for number in left.rows().row_numbers()? {
                        writer.selected(left, &output_columns, number);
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
                    return run_single_key(
                        left,
                        right,
                        left.column(*left_ord),
                        *right_ord,
                        policy,
                        &output_columns,
                        writer,
                    );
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
                let lhs = left.cursors(&ordered_left);
                match (lhs.as_slice(), ordered_right.as_slice()) {
                    ([], []) => Ok(()),
                    ([left_col], [right_col]) => run_single_key(
                        left,
                        right,
                        *left_col,
                        *right_col,
                        policy,
                        &output_columns,
                        writer,
                    ),
                    _ => run_multi_key_probe(
                        left,
                        right,
                        policy,
                        &ordered_right,
                        &lhs,
                        &output_columns,
                        writer,
                    ),
                }
            },
        )
    }
}
