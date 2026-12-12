//! Group spellings by their interned identities and read fixed-width numeric keys once.
use crate::kernels::concepts::columns::schema::OpenedColumns;
use crate::operator_catalog::collections::operators::ordered_match::types::{
    Input, Matches, NumericKey, OrderedKey, OrderedRow, Pairing, Part,
};
use crate::operator_catalog::concepts::arguments::types::{AsOfBound, OutputColumn, Side};
use crate::operator_catalog::concepts::columns::interface::RowWrite;
use crate::operator_catalog::concepts::columns::service::{
    bind_columns, open_column, opened_columns, ordinal, ordinals, row_numbers,
};
use crate::operator_catalog::concepts::ordered_match_keys::schema::{Key, SemanticKey};
use crate::operator_catalog::concepts::ordered_match_keys::service::{checked_semantic_key, part};
use crate::operator_catalog::errors::OperatorFault;
use rustc_hash::FxHashMap;
use ryo_symbols::{Dictionary, Lookup as _};
use ryo_table::{
    CellKind, CellWord, ColumnName, ColumnNumber, ColumnRead as _, RowHit, RowNumber, Shape,
    TableColumns,
};

/// Pack the signed lexicographic order of two numeric columns into one sortable scalar.
pub(super) fn numeric_pair<'a, Rows>(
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
fn symbol_groups<'a, Rows>(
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
fn visit_rows<'a, Rows>(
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
fn ordered_rows<'a, Rows, K>(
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

/// Groups use the original inline key hash and visit order.
type Groups<'a, Cursor> = FxHashMap<Key<'a, Cursor>, Vec<OrderedRow>>;

/// Partition an as-of input by its raw equality words, retaining the original group traversal.
fn groups<'a, 'b, Rows>(
    input: &Input<'a, Rows>,
    columns: &[ColumnNumber],
    bound: &'b [Rows::Cursor<'a>],
    excluded: Option<&[CellWord]>,
    opened: &mut OpenedColumns<Rows::Cursor<'a>>,
) -> Result<Groups<'b, Rows::Cursor<'a>>, OperatorFault>
where
    Rows: TableColumns,
{
    let mut groups = Groups::default();
    let filter = if let Some(files) = excluded {
        let Some((kind, cursor)) = columns.iter().zip(bound).find_map(|(&id, &cursor)| {
            let kind = input.rows.kind(id);
            matches!(kind, CellKind::File | CellKind::Node).then_some((kind, cursor))
        }) else {
            return Ok(groups);
        };
        Some((files, kind, cursor))
    } else {
        None
    };
    let includes = |row| {
        if filter.is_none_or(|(files, kind, cursor)| {
            let value = u64::from(cursor.at(row));
            let home = if kind == CellKind::Node {
                value >> u32::BITS
            } else {
                value
            };
            value != u64::MAX && !files.contains(&home.into())
        }) {
            RowHit::Hit
        } else {
            RowHit::Miss
        }
    };
    visit_rows(input, opened, includes, |point| {
        let key = Key {
            columns: bound,
            row: point.1,
        };
        groups.entry(key).or_default().push(point);
        Ok(())
    })?;
    Ok(groups)
}

/// Resolve a single grouping column once per input row. Dictionary bytes are borrowed.
fn single_key<'a, 'd, Rows>(
    input: &Input<'a, Rows>,
    column: ColumnNumber,
    kind: CellKind,
    dictionary: &'d Dictionary,
    opened: &mut OpenedColumns<Rows::Cursor<'a>>,
) -> Result<Vec<OrderedKey<Part<'d>>>, OperatorFault>
where
    Rows: TableColumns,
{
    let cursor = open_column(opened, input.rows, column);
    ordered_rows(input, opened, |row| {
        let word = cursor.at(row);
        if kind == CellKind::Symbol && u64::from(word) >= u64::from(dictionary.count()) {
            return Err(OperatorFault::ShapeMismatch);
        }
        Ok(part(dictionary, kind, word))
    })
}

/// Composite keys refer to their original row. Key width does not change row storage.
fn composite_keys<'a, 'b, Rows>(
    input: &Input<'a, Rows>,
    bound: &'b [Rows::Cursor<'a>],
    dictionary: &'b Dictionary,
    kinds: &'b [CellKind],
    opened: &mut OpenedColumns<Rows::Cursor<'a>>,
) -> Result<Vec<OrderedKey<SemanticKey<'b, Rows::Cursor<'a>>>>, OperatorFault>
where
    Rows: TableColumns,
{
    ordered_rows(input, opened, |row| {
        checked_semantic_key(
            Key {
                columns: bound,
                row,
            },
            dictionary,
            kinds,
        )
    })
}

/// Merge rows in semantic key and signed order, consuming each right-hand row at most once.
fn consume<K>(
    left: &[OrderedKey<K>],
    right: &[OrderedKey<K>],
    mut emit: impl FnMut(RowNumber, RowNumber),
) -> Result<(), OperatorFault>
where
    K: Ord,
{
    for side in [right, left] {
        if side
            .windows(2)
            .any(|pair| matches!(pair, [first,second] if first.key == second.key && first.point.0 == second.point.0))
        {
            return Err(OperatorFault::DuplicateOrder);
        }
    }
    let mut remaining = right.iter().peekable();
    for entry in left {
        while remaining
            .next_if(|candidate| {
                candidate.key < entry.key
                    || (candidate.key == entry.key && candidate.point.0 <= entry.point.0)
            })
            .is_some()
        {}
        if let Some(matched) = remaining.next_if(|candidate| candidate.key == entry.key) {
            emit(entry.point.1, matched.point.1);
        }
    }
    Ok(())
}

/// A resolved output column uses the reader for its side.
enum Pick<Left, Right> {
    /// A column of the left source.
    Left(Left),
    /// A column of the right source.
    Right(Right),
}

/// Consume strictly later rows, or emit every right-hand tie at the selected nearest order.
fn join_group(
    left: &[OrderedRow],
    right: &[OrderedRow],
    bound: AsOfBound,
    mut emit: impl FnMut(RowNumber, RowNumber),
) {
    for &(order, left_row) in left {
        let lower = right.partition_point(|candidate| candidate.0 < order);
        let upper = right.partition_point(|candidate| candidate.0 <= order);
        let index = match bound {
            AsOfBound::After => Some(upper),
            AsOfBound::AtOrAfter => Some(lower),
            AsOfBound::Before => lower.checked_sub(1),
            AsOfBound::AtOrBefore => upper.checked_sub(1),
        };
        if let Some(&(value, _)) = index.and_then(|position| right.get(position)) {
            let first = right.partition_point(|candidate| candidate.0 < value);
            for &(_, right_row) in right
                .get(first..)
                .unwrap_or_default()
                .iter()
                .take_while(|candidate| candidate.0 == value)
            {
                emit(left_row, right_row);
            }
        }
    }
}

/// Bind each grouping kind against its own declared input schema.
fn key_kinds(shape: &Shape, keys: &[ColumnName]) -> Result<Vec<CellKind>, OperatorFault> {
    keys.iter()
        .map(|key| {
            crate::operator_catalog::concepts::columns::service::named(shape, key)
                .map(|column| column.kind)
        })
        .collect()
}

/// Consume matching inputs in key and order sequence using the cursors shared with projection.
fn consume_inputs<'a, Rows>(
    left: &Input<'a, Rows>,
    right: &Input<'a, Rows>,
    left_opened: &mut OpenedColumns<Rows::Cursor<'a>>,
    right_opened: &mut OpenedColumns<Rows::Cursor<'a>>,
    dictionary: &Dictionary,
    mut emit: impl FnMut(RowNumber, RowNumber),
) -> Result<(), OperatorFault>
where
    Rows: TableColumns,
{
    let kinds = key_kinds(left.shape, left.keys)?;
    if kinds != key_kinds(right.shape, right.keys)? {
        return Err(OperatorFault::ShapeMismatch);
    }
    let left_ids = ordinals(left.shape, left.keys)?;
    let right_ids = ordinals(right.shape, right.keys)?;
    match (left_ids.as_slice(), right_ids.as_slice(), kinds.as_slice()) {
        ([left_key], [right_key], [CellKind::Symbol]) => {
            symbol_groups(
                left,
                right,
                [*left_key, *right_key],
                [left_opened, right_opened],
                dictionary,
                emit,
            )?;
        }
        ([left_key], [right_key], [kind]) => {
            let left = single_key(left, *left_key, *kind, dictionary, left_opened)?;
            let right = single_key(right, *right_key, *kind, dictionary, right_opened)?;
            consume(&left, &right, &mut emit)?;
        }
        ([left_a, left_b], [right_a, right_b], [CellKind::Number, CellKind::Number]) => {
            let left = numeric_pair(left, [*left_a, *left_b], left_opened)?;
            let right = numeric_pair(right, [*right_a, *right_b], right_opened)?;
            consume(&left, &right, &mut emit)?;
        }
        _ => {
            let left_keys = bind_columns(left_opened, left.rows, &left_ids);
            let right_keys = bind_columns(right_opened, right.rows, &right_ids);
            let left = composite_keys(left, left_keys.as_ref(), dictionary, &kinds, left_opened)?;
            let right =
                composite_keys(right, right_keys.as_ref(), dictionary, &kinds, right_opened)?;
            consume(&left, &right, &mut emit)?;
        }
    }
    Ok(())
}

impl<Owner: crate::operator_catalog::concepts::observation::interface::OperationInstruments>
    super::interface::OrderedPairing for Owner
{
    fn pair_rows<Rows>(
        &self,
        left: &Input<'_, Rows>,
        right: &Input<'_, Rows>,
        output: &[OutputColumn],
        pairing: Pairing<'_>,
        excluded: Option<&[CellWord]>,
        writer: &mut impl RowWrite,
    ) -> Result<(), OperatorFault>
    where
        Rows: TableColumns,
    {
        use instrumentation::Instruments as _;
        if left.keys.len() != right.keys.len() {
            return Err(OperatorFault::ShapeMismatch);
        }
        let mut left_opened = opened_columns();
        let mut right_opened = opened_columns();
        let mut picks = Vec::with_capacity(output.len());
        for column in output {
            let selection = match column.side {
                Side::Left => {
                    let at = ordinal(left.shape, &column.column)?;
                    (
                        left.rows.kind(at),
                        Pick::Left(open_column(&mut left_opened, left.rows, at)),
                    )
                }
                Side::Right => {
                    let at = ordinal(right.shape, &column.column)?;
                    (
                        right.rows.kind(at),
                        Pick::Right(open_column(&mut right_opened, right.rows, at)),
                    )
                }
            };
            picks.push(selection);
        }
        let pick = |column: ColumnNumber| {
            picks.get(usize::try_from(u32::from(column)).unwrap_or(usize::MAX))
        };
        let mut emit = |left_row, right_row| {
            crate::operator_catalog::concepts::columns::service::append_row(
                writer,
                picks.len().into(),
                |column| pick(column).map_or(CellKind::Number, |(kind, _)| *kind),
                |column| {
                    pick(column).map_or_else(CellWord::default, |(_, source)| match source {
                        Pick::Left(cursor) => cursor.at(left_row),
                        Pick::Right(cursor) => cursor.at(right_row),
                    })
                },
            );
        };
        match pairing {
            Pairing::Consume(dictionary) => self.operation_observer().measure_result(
                concat!(module_path!(), stringify!(::consume_inputs)).into(),
                || {
                    consume_inputs(
                        left,
                        right,
                        &mut left_opened,
                        &mut right_opened,
                        dictionary,
                        emit,
                    )
                },
            )?,
            Pairing::Nearest(bound) => {
                let left_ids = ordinals(left.shape, left.keys)?;
                let left_keys = bind_columns(&mut left_opened, left.rows, &left_ids);
                let left_groups =
                    groups(left, &left_ids, left_keys.as_ref(), None, &mut left_opened)?;
                let right_ids = ordinals(right.shape, right.keys)?;
                let right_keys = bind_columns(&mut right_opened, right.rows, &right_ids);
                let mut right_groups = groups(
                    right,
                    &right_ids,
                    right_keys.as_ref(),
                    excluded,
                    &mut right_opened,
                )?;
                // As-of retains the original evaluator's group visit order and input row order within a group.
                let matched = left_groups.into_iter().filter_map(|(key, left_rows)| {
                    right_groups
                        .remove(&key)
                        .map(|right_rows| (left_rows, right_rows))
                });
                for (left_rows, mut right_rows) in matched {
                    right_rows.sort_unstable();
                    join_group(&left_rows, &right_rows, bound, &mut emit);
                }
            }
        }
        Ok(())
    }
}
