//! Arguments of the ordered-match operator.
use crate::operator_catalog::concepts::arguments::types::OutputColumn;
use crate::operator_catalog::concepts::arguments::types::Side;
use crate::operator_catalog::concepts::arguments::types::StepInputs;
use crate::operator_catalog::concepts::columns::schema::ShapedInput;
use crate::prepare::concepts::steps::types::StepNumber;

/// `ordered-match`: left and right rows of one key paired in the order of their order columns.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct OrderedMatchArguments {
    /// The left rows.
    pub left: StepNumber,
    /// The right rows.
    pub right: StepNumber,
    /// The left key's columns.
    pub left_on: Vec<ColumnName>,
    /// The right key's columns.
    pub right_on: Vec<ColumnName>,
    /// The left order column.
    pub left_order: ColumnName,
    /// The right order column.
    pub right_order: ColumnName,
    /// The columns written, each from one side.
    pub output: Vec<OutputColumn>,
}

/// The input steps read by this call, in written order.
pub(crate) fn inputs(arguments: &OrderedMatchArguments) -> StepInputs {
    StepInputs(vec![arguments.left, arguments.right])
}

use crate::operator_catalog::concepts::columns::service::sided;
use crate::operator_catalog::errors::OperatorFault;
use ryo_table::Shape;
/// Derive this operator’s output columns without reading any rows.
pub(crate) fn shape(
    arguments: &OrderedMatchArguments,
    shapes: &[&Shape],
) -> Result<Shape, OperatorFault> {
    sided(shapes, &arguments.output)
}

use super::types::{Input, OrderedKey, OrderedRow, Part};
use crate::kernels::concepts::columns::schema::OpenedColumns;
use crate::operator_catalog::concepts::arguments::types::AsOfBound;
use crate::operator_catalog::concepts::columns::service::{
    bind_columns, open_column, opened_columns, ordinal, ordinals,
};
use crate::operator_catalog::concepts::ordered_match_groups::service::{ordered_rows, visit_rows};
use crate::operator_catalog::concepts::ordered_match_keys::schema::{Key, SemanticKey};
use crate::operator_catalog::concepts::ordered_match_keys::service::{checked_semantic_key, part};
use ryo_symbols::Lookup as _;

use crate::operator_catalog::concepts::columns::interface::RowWrite;
use rustc_hash::FxHashMap;
use ryo_symbols::Dictionary;
use ryo_table::{
    CellKind, CellWord, ColumnName, ColumnNumber, ColumnRead as _, RowNumber, TableColumns,
};

/// How each input row selects the right-hand rows of the same key.
#[derive(Clone, Copy)]
pub(crate) enum Pairing<'a> {
    /// Take each strictly later right row at most once.
    Consume(&'a Dictionary),
    /// Include all ties at the nearest permitted position.
    Nearest(AsOfBound),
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
            ryo_table::RowHit::Hit
        } else {
            ryo_table::RowHit::Miss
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
            crate::operator_catalog::concepts::ordered_match_groups::service::symbol_groups(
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
            let left =
                crate::operator_catalog::concepts::ordered_match_groups::service::numeric_pair(
                    left,
                    [*left_a, *left_b],
                    left_opened,
                )?;
            let right =
                crate::operator_catalog::concepts::ordered_match_groups::service::numeric_pair(
                    right,
                    [*right_a, *right_b],
                    right_opened,
                )?;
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

/// Join paired inputs in original group order and project the written output columns.
pub(in crate::operator_catalog) fn run<Rows>(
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
    let pick =
        |column: ColumnNumber| picks.get(usize::try_from(u32::from(column)).unwrap_or(usize::MAX));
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
        Pairing::Consume(dictionary) => consume_inputs(
            left,
            right,
            &mut left_opened,
            &mut right_opened,
            dictionary,
            emit,
        )?,
        Pairing::Nearest(bound) => {
            let left_ids = ordinals(left.shape, left.keys)?;
            let left_keys = bind_columns(&mut left_opened, left.rows, &left_ids);
            let left_groups = groups(left, &left_ids, left_keys.as_ref(), None, &mut left_opened)?;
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

item!(OrderedMatch, OrderedMatchArguments);

impl<Owner: crate::operator_catalog::concepts::observation::interface::OperationInstruments>
    super::super::interface::OrderedMatchKernel for Owner
{
    type Arguments = OrderedMatchArguments;
    /// Consume later rows once per key in order.
    fn write_ordered_match<T>(
        &self,
        arguments: &OrderedMatchArguments,
        left: ShapedInput<'_, T>,
        right: ShapedInput<'_, T>,
        dictionary: &Dictionary,
        out: &mut impl RowWrite,
    ) -> Result<(), OperatorFault>
    where
        T: TableColumns,
    {
        use instrumentation::Instruments as _;
        self.operation_observer()
            .measure(concat!(module_path!(), stringify!(::run)).into(), || {
                run(
                    &Input {
                        rows: left.rows,
                        shape: left.shape,
                        keys: &arguments.left_on,
                        order: &arguments.left_order,
                    },
                    &Input {
                        rows: right.rows,
                        shape: right.shape,
                        keys: &arguments.right_on,
                        order: &arguments.right_order,
                    },
                    &arguments.output,
                    Pairing::Consume(dictionary),
                    None,
                    out,
                )
            })
    }
}
