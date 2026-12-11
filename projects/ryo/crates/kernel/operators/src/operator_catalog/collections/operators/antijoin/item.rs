//! Arguments of the antijoin operator.
use crate::operator_catalog::concepts::arguments::types::StepInputs;
use crate::prepare::concepts::steps::types::StepNumber;

/// `antijoin`: the rows of the left input whose key no row of the right input has.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct AntijoinArguments {
    /// The rows kept.
    pub left: StepNumber,
    /// The rows that remove them.
    pub right: StepNumber,
    /// The left key's columns.
    pub left_on: Vec<ryo_table::ColumnName>,
    /// The right key's columns, in the same order.
    pub right_on: Vec<ryo_table::ColumnName>,
}

/// The input steps read by this call, in written order.
pub(crate) fn inputs(arguments: &AntijoinArguments) -> StepInputs {
    StepInputs(vec![arguments.left, arguments.right])
}

use crate::operator_catalog::concepts::columns::service::first;
use crate::operator_catalog::errors::OperatorFault;
use ryo_table::Shape;
/// Derive this operator’s output columns without reading any rows.
pub(crate) fn shape(_: &AntijoinArguments, shapes: &[&Shape]) -> Result<Shape, OperatorFault> {
    Ok(first(shapes)?.clone())
}

/// Exclude a left row when the right-hand store finds its complete key.
pub(crate) fn run(
    arguments: &AntijoinArguments,
    left: &impl ryo_table::TableColumns,
    right: &impl ryo_table::TableRead,
    left_shape: &Shape,
    right_shape: &Shape,
    writer: &mut impl ryo_table::TableWrite,
) -> Result<(), OperatorFault> {
    run_with_elision(
        arguments,
        left,
        right,
        left_shape,
        right_shape,
        crate::operator_catalog::concepts::arguments::types::FileDomain::General,
        writer,
    )
}

/// Precomputed composite Fx hash over all antijoin key columns.
#[derive(Clone, Copy, PartialEq, Eq)]
struct KeyHash(u64);

/// Distinct left-hand key group ordinal assigned in encounter order.
#[derive(Clone, Copy, PartialEq, Eq)]
struct KeyGroup(u32);

/// Whether two composite keys match cell-for-cell across all key columns.
#[derive(Clone, Copy, PartialEq, Eq)]
enum KeyEquality {
    /// Every key column holds the same cell word.
    Same,
    /// At least one key column differs.
    Different,
}

/// One representative right-hand row stored in a composite-key antijoin hash table.
#[derive(Clone, Copy)]
struct RightKeyEntry {
    /// Precomputed composite hash over all right key columns.
    hash: KeyHash,
    /// Representative right-hand row supplying the composite key cells.
    row: ryo_table::RowNumber,
}

/// One distinct left-hand key group stored when indexing the smaller left side.
#[derive(Clone, Copy)]
struct LeftKeyEntry {
    /// Precomputed composite hash over all left key columns.
    hash: KeyHash,
    /// Representative left-hand row supplying the composite key cells.
    row: ryo_table::RowNumber,
    /// Distinct group ordinal assigned to all left rows sharing this key.
    group: KeyGroup,
}

/// Whether a distinct left-hand key group has been matched by at least one right-hand row.
#[derive(Clone, Copy, PartialEq, Eq)]
enum KeyMatch {
    /// No right-hand row has matched this key group yet.
    Unmatched,
    /// At least one right-hand row has matched this key group.
    Matched,
}

/// Compute an order-sensitive Fx hash over two or more key columns at `row`.
#[inline]
fn composite_hash<C>(cols: &[C], row: ryo_table::RowNumber) -> KeyHash
where
    C: ryo_table::ColumnRead,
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
    left_row: ryo_table::RowNumber,
    right: &[R],
    right_row: ryo_table::RowNumber,
) -> KeyEquality
where
    L: ryo_table::ColumnRead,
    R: ryo_table::ColumnRead,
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

/// Index the right-hand composite keys and emit every non-matching left-hand row.
fn run_composite_right_indexed<L, R>(
    left: &L,
    right: &R,
    lhs: &[L::Cursor<'_>],
    rhs: &[R::Cursor<'_>],
    output_columns: &[L::Cursor<'_>],
    writer: &mut impl ryo_table::TableWrite,
) -> Result<(), OperatorFault>
where
    L: ryo_table::TableColumns,
    R: ryo_table::TableColumns,
{
    use crate::operator_catalog::concepts::columns::service::{row_numbers, selected};
    let mut table: hashbrown::HashTable<RightKeyEntry> =
        hashbrown::HashTable::with_capacity(usize::from(right.rows()));
    for row in row_numbers(right.rows())? {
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
    for number in row_numbers(left.rows())? {
        let hash = composite_hash(lhs, number);
        let hit = table
            .find(hash.0, |entry| {
                entry.hash == hash
                    && composite_equal(lhs, number, rhs, entry.row) == KeyEquality::Same
            })
            .is_some();
        if !hit {
            selected(writer, left, output_columns, number);
        }
    }
    Ok(())
}

/// Index the smaller left-hand composite keys, scan right with early exit, and emit unmatched rows.
fn run_composite_left_indexed<L, R>(
    left: &L,
    right: &R,
    lhs: &[L::Cursor<'_>],
    rhs: &[R::Cursor<'_>],
    output_columns: &[L::Cursor<'_>],
    writer: &mut impl ryo_table::TableWrite,
) -> Result<(), OperatorFault>
where
    L: ryo_table::TableColumns,
    R: ryo_table::TableColumns,
{
    use crate::operator_catalog::concepts::columns::service::{row_numbers, selected};
    let left_len = usize::from(left.rows());
    let mut table: hashbrown::HashTable<LeftKeyEntry> =
        hashbrown::HashTable::with_capacity(left_len);
    let mut row_groups: Vec<KeyGroup> = Vec::with_capacity(left_len);
    let mut distinct_count = 0_u32;
    for row in row_numbers(left.rows())? {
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
    for right_row in row_numbers(right.rows())? {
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
    for (number, &group) in row_numbers(left.rows())?.zip(&row_groups) {
        if matched.get(usize::try_from(group.0).unwrap_or(usize::MAX)) == Some(&KeyMatch::Unmatched)
        {
            selected(writer, left, output_columns, number);
        }
    }
    Ok(())
}

/// Exclude a left row when the right-hand store finds its complete key, ordering the primary
/// lookup column by selectivity and optionally eliding constant `CellKind::File` keys.
pub(crate) fn run_with_elision(
    arguments: &AntijoinArguments,
    left: &impl ryo_table::TableColumns,
    right: &impl ryo_table::TableRead,
    left_shape: &Shape,
    right_shape: &Shape,
    file_domain: crate::operator_catalog::concepts::arguments::types::FileDomain,
    writer: &mut impl ryo_table::TableWrite,
) -> Result<(), OperatorFault> {
    use crate::operator_catalog::concepts::columns::service::{
        all_columns, cursors, ordinals, row_numbers, selected,
    };
    use ryo_table::{CellKind, ColumnRead as _, RowHit, table::service::columns};
    if arguments.left_on.len() != arguments.right_on.len() {
        return Err(OperatorFault::ShapeMismatch);
    }
    let left_ords = ordinals(left_shape, &arguments.left_on)?;
    let right_ords = ordinals(right_shape, &arguments.right_on)?;
    let left_len = usize::from(left.rows());
    if left_len == 0 {
        return Ok(());
    }
    let output_columns = all_columns(left)?;
    let right_len = usize::from(right.rows());
    if right_len == 0 {
        for number in row_numbers(left.rows())? {
            selected(writer, left, &output_columns, number);
        }
        return Ok(());
    }
    let left_cols = columns(left_shape);
    let right_cols = columns(right_shape);
    let mut pairs: Vec<(ryo_table::ColumnNumber, ryo_table::ColumnNumber, CellKind)> = left_ords
        .into_iter()
        .zip(right_ords)
        .map(|(lo, ro)| {
            let lk = left_cols
                .get(usize::try_from(u32::from(lo)).unwrap_or(usize::MAX))
                .map_or(CellKind::File, |col| col.kind);
            let rk = right_cols
                .get(usize::try_from(u32::from(ro)).unwrap_or(usize::MAX))
                .map_or(CellKind::File, |col| col.kind);
            let kind = if lk == rk { lk } else { CellKind::File };
            (lo, ro, kind)
        })
        .collect();
    if file_domain
        == crate::operator_catalog::concepts::arguments::types::FileDomain::SingleFileClean
        && pairs.len() >= 2
        && pairs.iter().any(|(_, _, kind)| *kind != CellKind::File)
    {
        pairs.retain(|(_, _, kind)| *kind != CellKind::File);
    }
    let (ordered_left, ordered_right): (Vec<_>, Vec<_>) =
        pairs.into_iter().map(|(lo, ro, _)| (lo, ro)).unzip();
    let lhs = cursors(left, &ordered_left);
    match (lhs.as_slice(), ordered_right.as_slice()) {
        ([], []) => Ok(()),
        ([left_col], [right_col]) => {
            for number in row_numbers(left.rows())? {
                if right.find(*right_col, left_col.at(number), |_| RowHit::Hit) != RowHit::Hit {
                    selected(writer, left, &output_columns, number);
                }
            }
            Ok(())
        }
        _ => {
            let rhs = cursors(right, &ordered_right);
            if right_len <= left_len {
                run_composite_right_indexed(left, right, &lhs, &rhs, &output_columns, writer)
            } else {
                run_composite_left_indexed(left, right, &lhs, &rhs, &output_columns, writer)
            }
        }
    }
}

item!(Antijoin, AntijoinArguments);
