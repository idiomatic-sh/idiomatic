//! Group spellings by their interned identities and read fixed-width numeric keys once.
use crate::kernels::concepts::columns::schema::OpenedColumns;
use crate::operator_catalog::collections::operators::ordered_match::types::{
    Input, Matches, NumericKey, OrderedKey, OrderedRow,
};
use crate::operator_catalog::concepts::arguments::types::Side;
use crate::operator_catalog::concepts::columns::service::{open_column, ordinal, row_numbers};
use crate::operator_catalog::errors::OperatorFault;
use rustc_hash::FxHashMap;
use ryo_symbols::{Dictionary, Lookup as _};
use ryo_table::{CellKind, ColumnNumber, ColumnRead as _, RowHit, RowNumber, TableColumns};

/// Pack the signed lexicographic order of two numeric columns into one sortable scalar.
pub(crate) fn numeric_pair<'a, Rows>(
    input: &Input<'a, Rows>,
    columns: [ColumnNumber; 2],
    opened: &mut OpenedColumns<Rows::Cursor<'a>>,
) -> Result<Vec<OrderedKey<NumericKey>>, OperatorFault>
where
    Rows: TableColumns,
{
    let [first, second] = columns.map(|column| open_column(opened, input.rows, column));
    let biased = |word| u128::from(u64::from(word) ^ (i64::MIN.cast_unsigned()));
    ordered_rows(input, opened, |row| {
        Ok(NumericKey(
            (biased(first.at(row)) << u64::BITS) | biased(second.at(row)),
        ))
    })
}

/// Sort the *distinct* spellings lexically; within a word only signed positions matter.
pub(crate) fn symbol_groups<'a, Rows>(
    left: &Input<'a, Rows>,
    right: &Input<'a, Rows>,
    columns: [ColumnNumber; 2],
    opened: [&mut OpenedColumns<Rows::Cursor<'a>>; 2],
    dictionary: &Dictionary,
    mut emit: impl FnMut(RowNumber, RowNumber),
) -> Result<(), OperatorFault>
where
    Rows: TableColumns,
{
    let mut groups = FxHashMap::default();
    let ceiling = u64::from(dictionary.count());
    let [left_column, right_column] = columns;
    let [left_opened, right_opened] = opened;
    for (side, input, column, side_opened) in [
        (Side::Left, left, left_column, left_opened),
        (Side::Right, right, right_column, right_opened),
    ] {
        let words = open_column(side_opened, input.rows, column);
        visit_rows(
            input,
            side_opened,
            |_| RowHit::Hit,
            |point| {
                let word = words.at(point.1);
                if u64::from(word) >= ceiling {
                    return Err(OperatorFault::ShapeMismatch);
                }
                let entry: &mut Matches = groups.entry(word).or_default();
                match side {
                    Side::Left => entry.left.push(point),
                    Side::Right => entry.right.push(point),
                }
                Ok(())
            },
        )?;
    }
    let mut groups = groups
        .into_iter()
        .map(|(word, group)| {
            let bytes: &[u8] = dictionary
                .text(crate::operator_catalog::concepts::columns::service::low_ordinal(word))
                .into();
            (bytes, group)
        })
        .collect::<Vec<_>>();
    groups.sort_unstable_by(|first, second| first.0.cmp(second.0));
    // Reserved IDs can have identical bytes. They are one semantic group.
    groups.dedup_by(|later, earlier| {
        if earlier.0 != later.0 {
            return false;
        }
        earlier.1.left.append(&mut later.1.left);
        earlier.1.right.append(&mut later.1.right);
        true
    });
    for (_, group) in &mut groups {
        for side in [&mut group.left, &mut group.right] {
            side.sort_unstable();
            if side
                .windows(2)
                .any(|pair| matches!(pair,[first,second] if first.0 == second.0))
            {
                return Err(OperatorFault::DuplicateOrder);
            }
        }
    }
    for (_, group) in groups {
        let mut remaining = group.right.into_iter().peekable();
        for (position, row) in group.left {
            while remaining
                .next_if(|candidate| candidate.0 <= position)
                .is_some()
            {}
            if let Some((_, matched)) = remaining.next() {
                emit(row, matched);
            }
        }
    }
    Ok(())
}

/// Partition rows into the original key groups. An explicit file filter requires a scoped key.
pub(crate) fn visit_rows<'a, Rows>(
    input: &Input<'a, Rows>,
    opened: &mut OpenedColumns<Rows::Cursor<'a>>,
    includes: impl Fn(RowNumber) -> RowHit,
    mut accept: impl FnMut(OrderedRow) -> Result<(), OperatorFault>,
) -> Result<(), OperatorFault>
where
    Rows: TableColumns,
{
    let order_position = ordinal(input.shape, input.order)?;
    if input.rows.kind(order_position) != CellKind::Number {
        return Err(OperatorFault::ShapeMismatch);
    }
    let order = open_column(opened, input.rows, order_position);
    for row in row_numbers(input.rows.rows())? {
        if includes(row) == RowHit::Miss {
            continue;
        }
        let point = (u64::from(order.at(row)).cast_signed(), row);
        accept(point)?;
    }
    Ok(())
}

/// Keep one sortable descriptor per row, borrowing the input and its spelling storage.
pub(crate) fn ordered_rows<'a, Rows, K>(
    input: &Input<'a, Rows>,
    opened: &mut OpenedColumns<Rows::Cursor<'a>>,
    mut key: impl FnMut(RowNumber) -> Result<K, OperatorFault>,
) -> Result<Vec<OrderedKey<K>>, OperatorFault>
where
    Rows: TableColumns,
    K: Ord,
{
    let mut ordered = Vec::with_capacity(usize::from(input.rows.rows()));
    visit_rows(
        input,
        opened,
        |_| RowHit::Hit,
        |point| {
            ordered.push(OrderedKey {
                key: key(point.1)?,
                point,
            });
            Ok(())
        },
    )?;
    ordered.sort_unstable();
    Ok(ordered)
}
