//! Arguments of the ordered-match operator.
use crate::operator_catalog::concepts::arguments::types::OutputColumn;
use crate::operator_catalog::concepts::arguments::types::StepInputs;
use crate::operator_catalog::concepts::columns::schema::ShapedInput;
use crate::operator_catalog::concepts::input_shapes::interface::InputShapes as _;
use crate::operator_catalog::concepts::observation::interface::OperationInstruments;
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
fn inputs(arguments: &OrderedMatchArguments) -> StepInputs {
    StepInputs(vec![arguments.left, arguments.right])
}

use crate::operator_catalog::errors::OperatorFault;
use ryo_table::Shape;
/// Derive this operator’s output columns without reading any rows.
fn shape(arguments: &OrderedMatchArguments, shapes: &[&Shape]) -> Result<Shape, OperatorFault> {
    shapes.sided(&arguments.output)
}

use super::types::{Input, Pairing};
use crate::operator_catalog::concepts::columns::interface::RowWrite;
use crate::operator_catalog::concepts::ordered_match_groups::interface::OrderedPairing;
use ryo_symbols::Dictionary;
use ryo_table::{ColumnName, TableColumns};
item!(OrderedMatch, OrderedMatchArguments);

impl<Owner: OperationInstruments + OrderedPairing> super::super::interface::OrderedMatchKernel
    for Owner
{
    type Arguments = OrderedMatchArguments;
    /// Consume later rows once per key in order.
    fn write_ordered_match<T>(
        &self,
        arguments: &OrderedMatchArguments,
        left: ShapedInput<'_, T>,
        right: ShapedInput<'_, T>,
        dictionary: &Dictionary<impl instrumentation::Instruments>,
        out: &mut impl RowWrite,
    ) -> Result<(), OperatorFault>
    where
        T: TableColumns,
    {
        use instrumentation::Instruments as _;
        self.operation_observer()
            .measure(concat!(module_path!(), stringify!(::run)).into(), || {
                self.pair_rows(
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

use crate::kernels::concepts::columns::interface::OrderedProjection;
use crate::kernels::concepts::columns::schema::Pick;
use crate::operator_catalog::collections::operators::ordered_match::types::{
    BoundInput, Matches, NumericKey, OrderedKey, OrderedRow, Part, SignedWord, Spelling,
};
use crate::operator_catalog::concepts::arguments::types::{AsOfBound, Side};

use crate::operator_catalog::concepts::cell_ordinal::interface::CellOrdinal as _;
use crate::operator_catalog::concepts::column_cache::interface::ColumnCache as _;
use crate::operator_catalog::concepts::ordered_match_keys::interface::OrderedMerge;
use crate::operator_catalog::concepts::ordered_match_keys::schema::Key;
use crate::operator_catalog::concepts::read_columns::interface::ReadColumns as _;
use crate::operator_catalog::concepts::row_numbers::interface::RowNumbers as _;
use crate::operator_catalog::concepts::semantic_ordering::interface::SemanticOrdering;
use crate::operator_catalog::concepts::shape_columns::interface::ShapeColumns as _;
use crate::operator_catalog::concepts::write_projection::interface::WriteProjection as _;

use rustc_hash::FxHashMap;
use ryo_symbols::Lookup;
use ryo_table::{CellKind, CellWord, ColumnNumber, ColumnRead, RowHit, RowNumber};

use crate::operator_catalog::concepts::ordered_scan::interface::OrderedScan;
impl<'a, Rows: TableColumns> From<&Input<'a, Rows>> for BoundInput<'a, Rows> {
    fn from(input: &Input<'a, Rows>) -> Self {
        Self {
            columns: input.rows.opened_columns(),
            shape: input.shape,
            keys: input.keys,
            order: input.order,
        }
    }
}
impl<Rows: TableColumns> OrderedScan for BoundInput<'_, Rows> {
    fn numeric_pair(
        &mut self,
        columns: [ColumnNumber; 2],
    ) -> Result<Vec<OrderedKey<NumericKey>>, OperatorFault> {
        let [first, second] = columns.map(|column| self.columns.open_column(column));
        let biased = |word| u128::from(u64::from(word) ^ (i64::MIN.cast_unsigned()));
        self.ordered_rows(|row| {
            Ok(NumericKey(
                (biased(first.at(row)) << u64::BITS) | biased(second.at(row)),
            ))
        })
    }

    fn visit(
        &mut self,
        includes: impl Fn(RowNumber) -> RowHit,
        mut accept: impl FnMut(OrderedRow) -> Result<(), OperatorFault>,
    ) -> Result<(), OperatorFault> {
        let order_position = self.shape.ordinal(self.order)?;
        if self.columns.reader().kind(order_position) != CellKind::Number {
            return Err(OperatorFault::ShapeMismatch);
        }
        let order = self.columns.open_column(order_position);
        for row in self.columns.reader().rows().row_numbers()? {
            if includes(row) == RowHit::Miss {
                continue;
            }
            let point = (u64::from(order.at(row)).cast_signed(), row);
            accept(point)?;
        }
        Ok(())
    }

    fn ordered_rows<K>(
        &mut self,
        mut key: impl FnMut(RowNumber) -> Result<K, OperatorFault>,
    ) -> Result<Vec<OrderedKey<K>>, OperatorFault>
    where
        K: Ord,
    {
        let mut ordered = Vec::with_capacity(usize::from(self.columns.reader().rows()));
        self.visit(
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
}
/// Sort the *distinct* spellings lexically; within a word only signed positions matter.
fn symbol_groups<'a, Rows>(
    left: &mut BoundInput<'a, Rows>,
    right: &mut BoundInput<'a, Rows>,
    columns: [ColumnNumber; 2],
    dictionary: &impl Lookup,
    mut emit: impl FnMut(RowNumber, RowNumber),
) -> Result<(), OperatorFault>
where
    Rows: TableColumns,
{
    let mut groups = FxHashMap::default();
    let ceiling = u64::from(dictionary.count());
    let [left_column, right_column] = columns;

    for (side, input, column) in [
        (Side::Left, left, left_column),
        (Side::Right, right, right_column),
    ] {
        let words = input.columns.open_column(column);
        input.visit(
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
            let bytes: &[u8] = dictionary.text(word.low_ordinal()).into();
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

/// Groups use the original inline key hash and visit order.
type Groups<'a, Cursor> = FxHashMap<Key<'a, Cursor>, Vec<OrderedRow>>;

/// Partition an as-of input by its raw equality words, retaining the original group traversal.
fn groups<'a, 'b, Rows>(
    input: &mut BoundInput<'a, Rows>,
    columns: &[ColumnNumber],
    bound: &'b [Rows::Cursor<'a>],
    excluded: Option<&[CellWord]>,
) -> Result<Groups<'b, Rows::Cursor<'a>>, OperatorFault>
where
    Rows: TableColumns,
{
    let mut groups = Groups::default();
    let filter = if let Some(files) = excluded {
        let Some((kind, cursor)) = columns.iter().zip(bound).find_map(|(&id, &cursor)| {
            let kind = input.columns.reader().kind(id);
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
    input.visit(includes, |point| {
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
fn single_key<'d, Rows>(
    input: &mut BoundInput<'_, Rows>,
    column: ColumnNumber,
    kind: CellKind,
    dictionary: &'d impl Lookup,
) -> Result<Vec<OrderedKey<Part<'d>>>, OperatorFault>
where
    Rows: TableColumns,
{
    let cursor = input.columns.open_column(column);
    input.ordered_rows(|row| {
        let word = cursor.at(row);
        if kind == CellKind::Symbol && u64::from(word) >= u64::from(dictionary.count()) {
            return Err(OperatorFault::ShapeMismatch);
        }
        Ok(dictionary.part(kind, word))
    })
}

/// Composite keys refer to their original row. Key width does not change row storage.
fn composite_keys<'a, 'b, Rows>(
    input: &mut BoundInput<'a, Rows>,
    bound: &'b [Rows::Cursor<'a>],
    dictionary: &'b impl Lookup,
    kinds: &'b [CellKind],
) -> Result<Vec<OrderedKey<impl Ord>>, OperatorFault>
where
    Rows: TableColumns,
{
    input.ordered_rows(|row| {
        dictionary.checked_semantic_key(
            Key {
                columns: bound,
                row,
            },
            kinds,
        )
    })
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
        .map(|key| shape.named(key).map(|column| column.kind))
        .collect()
}

impl<Owner: OperationInstruments + OrderedProjection + OrderedMerge> OrderedPairing for Owner {
    fn consume_inputs<'a, Rows>(
        &self,
        left: &mut BoundInput<'a, Rows>,
        right: &mut BoundInput<'a, Rows>,
        dictionary: &impl Lookup,
        mut emit: impl FnMut(RowNumber, RowNumber),
    ) -> Result<(), OperatorFault>
    where
        Rows: TableColumns,
    {
        use instrumentation::Instruments as _;
        self.operation_observer().measure_result(
            "ryo_operators::operator_catalog::concepts::ordered_match_groups::service::consume_inputs".into(),
            || {
                let kinds = key_kinds(left.shape, left.keys)?;
                if kinds != key_kinds(right.shape, right.keys)? {
                    return Err(OperatorFault::ShapeMismatch);
                }
                let left_ids = left.shape.ordinals(left.keys)?;
                let right_ids = right.shape.ordinals(right.keys)?;
                match (left_ids.as_slice(), right_ids.as_slice(), kinds.as_slice()) {
                    ([left_key], [right_key], [CellKind::Symbol]) => {
                        symbol_groups(
                            left,
                            right,
                            [*left_key, *right_key],
                            dictionary,
                            emit,
                        )?;
                    }
                    ([left_key], [right_key], [kind]) => {
                        let left = single_key(left, *left_key, *kind, dictionary)?;
                        let right = single_key(right, *right_key, *kind, dictionary)?;
                        self.merge_keys(&left, &right, &mut emit)?;
                    }
                    (
                        [left_a, left_b],
                        [right_a, right_b],
                        [CellKind::Number, CellKind::Number],
                    ) => {
                        let left = left
                            .numeric_pair([*left_a, *left_b])?;
                        let right = right
                            .numeric_pair([*right_a, *right_b])?;
                        self.merge_keys(&left, &right, &mut emit)?;
                    }
                    _ => {
                        let left_keys = left.columns.bind_columns(&left_ids);
                        let right_keys = right.columns.bind_columns(&right_ids);
                        let left = composite_keys(
                            left,
                            left_keys.as_ref(),
                            dictionary,
                            &kinds,
                        )?;
                        let right = composite_keys(
                            right,
                            right_keys.as_ref(),
                            dictionary,
                            &kinds,
                        )?;
                        self.merge_keys(&left, &right, &mut emit)?;
                    }
                }
                Ok(())
            },
        )
    }

    fn pair_rows<Rows>(
        &self,
        left: &Input<'_, Rows>,
        right: &Input<'_, Rows>,
        output: &[OutputColumn],
        pairing: Pairing<'_, impl instrumentation::Instruments>,
        excluded: Option<&[CellWord]>,
        writer: &mut impl RowWrite,
    ) -> Result<(), OperatorFault>
    where
        Rows: TableColumns,
    {
        if left.keys.len() != right.keys.len() {
            return Err(OperatorFault::ShapeMismatch);
        }
        let left = &mut BoundInput::from(left);
        let right = &mut BoundInput::from(right);
        let picks = self.bind_projection(left, right, output)?;
        let pick = |column: ColumnNumber| {
            picks.get(usize::try_from(u32::from(column)).unwrap_or(usize::MAX))
        };
        let mut emit = |left_row, right_row| {
            writer.append_row(
                picks.len().into(),
                |column| pick(column).map_or(CellKind::Number, |column| column.kind),
                |column| {
                    pick(column).map_or_else(CellWord::default, |column| match &column.source {
                        Pick::Left(cursor) => cursor.at(left_row),
                        Pick::Right(cursor) => cursor.at(right_row),
                    })
                },
            );
        };
        match pairing {
            Pairing::Consume(dictionary) => self.consume_inputs(left, right, dictionary, emit)?,
            Pairing::Nearest(bound) => {
                let left_ids = left.shape.ordinals(left.keys)?;
                let left_keys = left.columns.bind_columns(&left_ids);
                let left_groups = groups(left, &left_ids, left_keys.as_ref(), None)?;
                let right_ids = right.shape.ordinals(right.keys)?;
                let right_keys = right.columns.bind_columns(&right_ids);
                let mut right_groups = groups(right, &right_ids, right_keys.as_ref(), excluded)?;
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

use std::cmp::Ordering;
/// Validated key whose comparisons borrow the injected spelling source.
struct SemanticKey<'a, Cursor, Symbols> {
    /// Projected columns and row.
    key: Key<'a, Cursor>,
    /// Shared spelling source for both join sides.
    symbols: &'a Symbols,
    /// Physical column kinds in projection order.
    kinds: &'a [CellKind],
}
impl<Symbols: Lookup> SemanticOrdering for Symbols {
    fn part(&self, kind: CellKind, word: CellWord) -> Part<'_> {
        match kind {
            CellKind::Symbol => Part::Text(Spelling(self.text(word.low_ordinal()).into())),
            CellKind::Number => Part::Number(SignedWord(u64::from(word).cast_signed())),
            CellKind::File | CellKind::Node | CellKind::Span | CellKind::Flag => Part::Word(word),
        }
    }

    fn checked_semantic_key<'a, Cursor>(
        &'a self,
        key: Key<'a, Cursor>,
        kinds: &'a [CellKind],
    ) -> Result<impl Ord + 'a, OperatorFault>
    where
        Cursor: ColumnRead,
    {
        if key.columns.len() != kinds.len() {
            return Err(OperatorFault::ShapeMismatch);
        }
        for (&column, &kind) in key.columns.iter().zip(kinds) {
            if kind == CellKind::Symbol && u64::from(column.at(key.row)) >= u64::from(self.count())
            {
                return Err(OperatorFault::ShapeMismatch);
            }
        }
        Ok(SemanticKey {
            key,
            symbols: self,
            kinds,
        })
    }
}

/// Compare a validated key one cell at a time without materializing its spellings.
trait KeyParts {
    /// Read semantic components in projection order.
    fn parts(&self) -> impl Iterator<Item = Part<'_>>;
}
impl<Cursor: ColumnRead, Symbols: SemanticOrdering> KeyParts for SemanticKey<'_, Cursor, Symbols> {
    fn parts(&self) -> impl Iterator<Item = Part<'_>> {
        self.key
            .columns
            .iter()
            .zip(self.kinds)
            .map(|(&column, &kind)| self.symbols.part(kind, column.at(self.key.row)))
    }
}
impl<Cursor: ColumnRead, Symbols: SemanticOrdering> Ord for SemanticKey<'_, Cursor, Symbols> {
    fn cmp(&self, other: &Self) -> Ordering {
        self.parts().cmp(other.parts())
    }
}
impl<Cursor: ColumnRead, Symbols: SemanticOrdering> PartialOrd
    for SemanticKey<'_, Cursor, Symbols>
{
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl<Cursor: ColumnRead, Symbols: SemanticOrdering> PartialEq for SemanticKey<'_, Cursor, Symbols> {
    fn eq(&self, other: &Self) -> bool {
        self.cmp(other).is_eq()
    }
}

impl<Cursor: ColumnRead, Symbols: SemanticOrdering> Eq for SemanticKey<'_, Cursor, Symbols> {}

impl<C, I, Ops, Fns> OrderedMerge for crate::kernels::service::KernelsService<C, I, Ops, Fns>
where
    Self: OperationInstruments,
{
    fn merge_keys<K>(
        &self,
        left: &[OrderedKey<K>],
        right: &[OrderedKey<K>],
        mut emit: impl FnMut(RowNumber, RowNumber),
    ) -> Result<(), OperatorFault>
    where
        K: Ord,
    {
        use instrumentation::Instruments as _;
        let point =
            "ryo_operators::operator_catalog::concepts::ordered_match_keys::service::merge_keys";
        self.operation_observer().measure_result(point.into(), || {
            for side in [right, left] {
                if side.array_windows::<2>().any(|[first, second]| {
                    first.key == second.key && first.point.0 == second.point.0
                }) {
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
        })
    }
}
