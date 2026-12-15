//! Resolve authored column names and output schemas without depending on catalog dispatch.
use crate::operands::types::{OutputColumn, Side, StepInputs};
use crate::operator_catalog::errors::OperatorFault;
use crate::steps::types::SourceOrdinal;
use crate::steps::types::StepNumber;

use ryo_table::table::{
    schema::Shape,
    types::{CellKind, ColumnName, ShapeColumn},
};

/// Read the primary input without manufacturing a schema for an unbound call.
pub(crate) fn first<'a>(inputs: &[&'a Shape]) -> Result<&'a Shape, OperatorFault> {
    inputs.first().copied().ok_or(OperatorFault::MissingInput)
}
/// Resolve a named step against its original written input ordering.
pub(crate) fn by_step<'a>(
    steps: &StepInputs,
    shapes: &[&'a Shape],
    step: StepNumber,
) -> Result<&'a Shape, OperatorFault> {
    shapes
        .get(usize::from(position(steps, step)?))
        .copied()
        .ok_or(OperatorFault::MissingInput)
}
/// Look up a column by its spelling, preserving the first duplicate and error payload.
pub(crate) fn named<'a>(
    source: &'a Shape,
    name: &ColumnName,
) -> Result<&'a ShapeColumn, OperatorFault> {
    source
        .as_ref()
        .iter()
        .find(|column| &column.name == name)
        .ok_or_else(|| {
            OperatorFault::NoColumnNamed(Box::new(
                crate::operator_catalog::errors::NoColumnNamedFault {
                    name: name.clone(),
                    shape: source.clone(),
                },
            ))
        })
}
/// Copy only the names and kinds requested by the projection.
pub(crate) fn pick(
    source: &Shape,
    names: &[ColumnName],
) -> Result<Vec<ShapeColumn>, OperatorFault> {
    names
        .iter()
        .map(|name| named(source, name).cloned())
        .collect()
}
/// Attach a planned column name to its resolved kind.
pub(crate) fn field(name: &ColumnName, kind: CellKind) -> ShapeColumn {
    ShapeColumn {
        name: name.clone(),
        kind,
    }
}
/// Retain input columns in order before adding synthesized columns.
pub(crate) fn append(source: &Shape, extra: impl IntoIterator<Item = ShapeColumn>) -> Shape {
    source
        .as_ref()
        .iter()
        .cloned()
        .chain(extra)
        .collect::<Vec<_>>()
        .into()
}
/// Resolve the requested output from exactly the specified side.
pub(crate) fn sided(inputs: &[&Shape], output: &[OutputColumn]) -> Result<Shape, OperatorFault> {
    let [left, right] = inputs else {
        return Err(OperatorFault::MissingInput);
    };
    let selected: Result<Vec<_>, _> = output
        .iter()
        .map(|item| {
            let shape = match item.side {
                Side::Left => left,
                Side::Right => right,
            };
            named(shape, &item.column).map(|column| field(&item.name, column.kind))
        })
        .collect();
    selected.map(Shape::from)
}

/// Find the authored input position of a referenced step.
pub(crate) fn position(
    inputs: &StepInputs,
    step: StepNumber,
) -> Result<SourceOrdinal, OperatorFault> {
    inputs
        .0
        .iter()
        .position(|input| *input == step)
        .map(SourceOrdinal::from)
        .ok_or(OperatorFault::MissingInput)
}

use crate::kernels::concepts::columns::schema::{
    BoundCursors, INLINE_COLUMNS, INLINE_OPEN, OpenedColumn, OpenedColumns, Row,
};
use crate::kernels::concepts::partitions::schema::{
    GraphColumns, PartitionGroup, PartitionHash, Partitions,
};
use crate::operator_catalog::concepts::columns::interface::RowWriteServicePort;

use ryo_table::{
    column_read::interface::ColumnReadServicePort as ColumnRead,
    stored_read::interface::StoredReadServicePort as StoredRead,
    table::{
        schema::ColumnNumber,
        types::{CellWord, Count, RowCount, RowNumber},
    },
    table_columns::interface::TableColumnsServicePort as TableColumns,
};
use std::hash::Hasher as _;

/// Resolve a named column against its input schema.
pub(crate) fn ordinal(shape: &Shape, name: &ColumnName) -> Result<ColumnNumber, OperatorFault> {
    borrowed_ordinal(shape, name.as_ref().into())
}

/// Look up a borrowed column spelling, owning it only when returning the missing-name diagnostic.
pub(crate) fn borrowed_ordinal(
    shape: &Shape,
    name: ryo_table::table::types::NameText<'_>,
) -> Result<ColumnNumber, OperatorFault> {
    ColumnNumber::try_from((shape, name)).map_err(|_cause| {
        OperatorFault::NoColumnNamed(Box::new(
            crate::operator_catalog::errors::NoColumnNamedFault {
                name: <&str>::from(name).to_owned().into(),
                shape: shape.clone(),
            },
        ))
    })
}

/// Check all addresses before reading any cell kind, retaining the first missing ordinal.
pub(crate) fn require_spans<const N: usize>(
    input: &impl StoredRead,
    operands: [ColumnNumber; N],
) -> Result<(), OperatorFault> {
    let width = usize::from(input.width());
    for index in operands {
        if usize::try_from(u32::from(index)).unwrap_or(usize::MAX) >= width {
            return Err(OperatorFault::NoSuchColumn { index });
        }
    }
    if operands
        .iter()
        .any(|&index| input.kind(index) != CellKind::Span)
    {
        return Err(OperatorFault::ShapeMismatch);
    }
    Ok(())
}

/// Build 139's words, prefixes and syntax renderer decode their symbol or node ID
/// from the low half of the table cell, including when its upper half is populated.
pub(crate) fn low_ordinal<T>(cell: CellWord) -> T
where
    T: From<u32>,
{
    let [least, second, third, fourth, ..] = u64::from(cell).to_le_bytes();
    T::from(u32::from_le_bytes([least, second, third, fourth]))
}

/// Open each requested column once; kernels keep the cursors through their complete scan.
pub(crate) fn cursors<'a, T>(reader: &'a T, ordinals: &[ColumnNumber]) -> Vec<T::Cursor<'a>>
where
    T: TableColumns,
{
    ordinals
        .iter()
        .map(|ordinal| reader.column(*ordinal))
        .collect::<Vec<<T as TableColumns>::Cursor<'a>>>()
}

/// Start an empty per-input column cache with no heap allocation.
pub(crate) fn opened_columns<C>() -> OpenedColumns<C>
where
    C: Copy,
{
    OpenedColumns {
        inline: [None; INLINE_OPEN],
        len: 0_usize.into(),
        overflow: Vec::new(),
    }
}

/// Return the already-opened cursor for `column`, or open and record it once.
pub(crate) fn open_column<'a, C, T>(
    opened: &mut OpenedColumns<C>,
    reader: &'a T,
    column: ColumnNumber,
) -> C
where
    C: Copy,
    T: TableColumns<Cursor<'a> = C>,
{
    let used = usize::from(opened.len);
    for entry in opened.inline.iter().take(used).flatten() {
        if entry.column == column {
            return entry.cursor;
        }
    }
    if let Some(entry) = opened.overflow.iter().find(|entry| entry.column == column) {
        return entry.cursor;
    }
    let cursor = reader.column(column);
    let entry = OpenedColumn { column, cursor };
    if let Some(slot) = opened.inline.get_mut(used) {
        *slot = Some(entry);
        opened.len = (used + 1).into();
    } else {
        opened.overflow.push(entry);
    }
    cursor
}

/// Bind every declared position once in caller order, reusing any previously opened column.
pub(crate) fn bind_columns<'a, C, T>(
    opened: &mut OpenedColumns<C>,
    reader: &'a T,
    columns: &[ColumnNumber],
) -> BoundCursors<C>
where
    C: Copy,
    T: TableColumns<Cursor<'a> = C>,
{
    bind_cursors(columns, |column| open_column(opened, reader, column))
}

/// Bind every declared position once, in caller order.
fn bind_cursors<C>(
    columns: &[ColumnNumber],
    mut open: impl FnMut(ColumnNumber) -> C,
) -> BoundCursors<C>
where
    C: Copy,
{
    let Some((&first, rest)) = columns.split_first() else {
        return BoundCursors::Empty;
    };
    if columns.len() > INLINE_COLUMNS {
        return BoundCursors::Wide(columns.iter().copied().map(open).collect());
    }
    let mut slots = [open(first); INLINE_COLUMNS];
    for (slot, &column) in slots.iter_mut().skip(1).zip(rest) {
        *slot = open(column);
    }
    BoundCursors::Short {
        slots,
        width: columns.len().into(),
    }
}

/// Open the complete row in its original column order.
pub(crate) fn all_columns<T>(reader: &T) -> Result<Vec<T::Cursor<'_>>, OperatorFault>
where
    T: TableColumns,
{
    check_width(reader)?;
    Ok((0..=u32::MAX)
        .take(usize::from(reader.width()))
        .map(|ordinal| reader.column(ordinal.into()))
        .collect::<Vec<<T as TableColumns>::Cursor<'_>>>())
}

/// Reject any physical column that could not be addressed by a `ColumnNumber`.
fn check_width(reader: &impl StoredRead) -> Result<(), OperatorFault> {
    u32::try_from(usize::from(reader.width()).saturating_sub(1))
        .map(|_| ())
        .map_err(|_cause| OperatorFault::ShapeMismatch)
}

/// Resolve named columns in the order specified by the call.
pub(crate) fn ordinals(
    shape: &Shape,
    names: &[ColumnName],
) -> Result<Vec<ColumnNumber>, OperatorFault> {
    names.iter().map(|name| ordinal(shape, name)).collect()
}

/// Address every readable row, including the maximal 32-bit ordinal.
pub(crate) fn row_numbers(
    count: RowCount,
) -> Result<impl Iterator<Item = RowNumber>, OperatorFault> {
    let length = usize::from(count);
    if length > 0 && u32::try_from(length - 1).is_err() {
        return Err(OperatorFault::ShapeMismatch);
    }
    Ok((0..=u32::MAX).take(length).map(RowNumber::from))
}

/// A writer can obtain each output value directly from its source without a separately owned row.
pub(crate) fn append_row(
    writer: &mut impl RowWriteServicePort,
    width: Count,
    kind: impl Fn(ColumnNumber) -> CellKind,
    value: impl Fn(ColumnNumber) -> CellWord,
) {
    writer.append(&Row { width, kind, value });
}

/// Publish a group's first key row and its computed number fields in the aggregate's declared order.
pub(crate) fn write_numbers(
    source: &impl StoredRead,
    first: RowNumber,
    keys: &[ColumnNumber],
    cursors: &[impl ColumnRead],
    numbers: &[CellWord],
    writer: &mut impl RowWriteServicePort,
) {
    let index = |column: ColumnNumber| usize::try_from(u32::from(column)).unwrap_or(usize::MAX);
    append_row(
        writer,
        (keys.len() + numbers.len()).into(),
        |field| {
            keys.get(index(field))
                .map_or(CellKind::Number, |&column| source.kind(column))
        },
        |field| {
            let at = index(field);
            match cursors.get(at) {
                Some(column) => column.at(first),
                None => *core::ops::Index::index(numbers, at - keys.len()),
            }
        },
    );
}

/// Forward an original row directly to the store, including its zero-column multiplicity.
pub(crate) fn selected(
    writer: &mut impl RowWriteServicePort,
    source: &impl StoredRead,
    columns: &[impl ColumnRead],
    row: RowNumber,
) {
    append_row(
        writer,
        source.width(),
        |column| source.kind(column),
        |column| column_value(columns, column, row),
    );
}

/// Append one computed field to a borrowed source row without materializing its prefix.
pub(crate) fn with_field(
    writer: &mut impl RowWriteServicePort,
    source: &impl StoredRead,
    columns: &[impl ColumnRead],
    at: RowNumber,
    field: CellKind,
    word: CellWord,
) {
    with_fields(writer, source, columns, at, 1.into(), |_| field, |_| word);
}

/// Lend the source prefix and produce each additional field only when the store reads it.
pub(crate) fn with_fields(
    writer: &mut impl RowWriteServicePort,
    source: &impl StoredRead,
    columns: &[impl ColumnRead],
    at: RowNumber,
    suffix: Count,
    kind: impl Fn(Count) -> CellKind,
    value: impl Fn(Count) -> CellWord,
) {
    let prefix = usize::from(source.width());
    let extra = |column: ColumnNumber| {
        usize::try_from(u32::from(column))
            .unwrap_or(usize::MAX)
            .checked_sub(prefix)
            .map(Count::from)
    };
    append_row(
        writer,
        (prefix + usize::from(suffix)).into(),
        |column| extra(column).map_or_else(|| source.kind(column), &kind),
        |column| extra(column).map_or_else(|| column_value(columns, column, at), &value),
    );
}

/// The output schema only asks for positions present in the bound prefix.
fn column_value(columns: &[impl ColumnRead], column: ColumnNumber, row: RowNumber) -> CellWord {
    let index = usize::try_from(u32::from(column)).unwrap_or(usize::MAX);
    core::ops::Index::index(columns, index).at(row)
}

/// Clear the former file while retaining the reusable bucket allocation.
pub(crate) fn clear_partitions(partitions: &mut Partitions) {
    partitions.groups.clear();
}

/// Resolve collisions by rereading both rows through the declared partition columns.
pub(crate) fn enter_partition(
    partitions: &mut Partitions,
    columns: &[impl ColumnRead],
    row: RowNumber,
) -> RowNumber {
    if columns.is_empty() {
        return 0.into();
    }
    let hash = partition_hash(columns.iter().map(|column| column.at(row)));
    partitions
        .groups
        .entry(
            hash.0,
            |entry| {
                entry.hash == hash
                    && columns
                        .iter()
                        .all(|column| column.at(row) == column.at(entry.first))
            },
            |entry| entry.hash.0,
        )
        .or_insert_with(|| PartitionGroup { hash, first: row })
        .get()
        .first
}

/// Read an externally supplied seed without manufacturing an owned key for it.
pub(crate) fn lookup_partition(
    partitions: &Partitions,
    columns: &[impl ColumnRead],
    values: &[CellWord],
) -> Option<RowNumber> {
    if columns.is_empty() {
        return Some(0.into());
    }
    let hash = partition_hash(values.iter().copied());
    partitions
        .groups
        .find(hash.0, |entry| {
            entry.hash == hash
                && columns
                    .iter()
                    .zip(values)
                    .all(|(column, value)| column.at(entry.first) == *value)
        })
        .map(|entry| entry.first)
}

/// Hashing a supplied key follows the same sequence as hashing its table row.
fn partition_hash(words: impl Iterator<Item = CellWord>) -> PartitionHash {
    let mut hash = rustc_hash::FxHasher::default();
    for word in words {
        hash.write_u64(u64::from(word));
    }
    PartitionHash(hash.finish())
}

/// Write one partitioned result directly from its representative input row.
pub(crate) fn emit_partitioned<C>(
    columns: &GraphColumns<C>,
    writer: &mut impl RowWriteServicePort,
    kinds: &[CellKind],
    first: RowNumber,
    origin: CellWord,
    destination: CellWord,
) where
    C: ColumnRead,
{
    let keys = columns.keys.as_ref();
    if keys.is_empty() {
        writer.row(&[origin, destination]);
        return;
    }
    let width = keys.len();
    append_row(
        writer,
        (width + columns.endpoints.len()).into(),
        |column| {
            let index = usize::try_from(u32::from(column)).unwrap_or(usize::MAX);
            kinds.get(index).copied().unwrap_or(if index == width {
                columns.endpoints[0]
            } else {
                columns.endpoints[1]
            })
        },
        |column| {
            let index = usize::try_from(u32::from(column)).unwrap_or(usize::MAX);
            if let Some(cursor) = keys.get(index) {
                cursor.at(first)
            } else if index == width {
                origin
            } else {
                destination
            }
        },
    );
}

use super::interface::{ColumnsServicePort, PairIo};
use crate::operator_catalog::concepts::ordered_match_groups::interface::OrderedMatchGroupsServicePort;
/// A single invocation over two independent column providers.
pub(super) struct ColumnsService<'a, I, M, L, R, W, const N: usize> {
    /// Recorder installed on the selected match worker.
    kit: &'a I,
    /// Ordered matching operations for these columns.
    matcher: &'a M,
    /// Primary row stream.
    left: &'a L,
    /// Indexable or column-only right input.
    right: &'a R,
    /// Additional traversal readers, if required.
    related: [&'a R; N],
    /// Exclusive output sink for the step.
    writer: &'a mut W,
}
impl<'a, I, M, L, R, W, const N: usize> ColumnsService<'a, I, M, L, R, W, N>
where
    I: instrumentation::Instruments,
{
    /// Bind all sources before any cursor is opened.
    pub(super) fn new(
        kit: &'a I,
        matcher: &'a M,
        left: &'a L,
        right: &'a R,
        related: [&'a R; N],
        writer: &'a mut W,
    ) -> Self {
        Self {
            kit,
            matcher,
            left,
            right,
            related,
            writer,
        }
    }
}
impl<'a, I, M, L, R, W, const N: usize> ColumnsServicePort<'a, N>
    for ColumnsService<'a, I, M, L, R, W, N>
where
    I: instrumentation::Instruments,
    M: OrderedMatchGroupsServicePort,
    L: TableColumns,
    R: TableColumns,
    W: RowWriteServicePort,
{
    type Kit = I;
    type Matcher = M;
    type Left = L;
    type Right = R;
    type Writer = W;
    fn recorder(&self) -> &'a I {
        self.kit
    }
    fn matcher(&self) -> &'a M {
        self.matcher
    }
    fn active_pair(&mut self) -> PairIo<'_, L, R, W, N> {
        PairIo {
            left: self.left,
            right: self.right,
            related: self.related,
            writer: self.writer,
        }
    }
    fn copy_matching(
        &mut self,
        order: &[ColumnNumber],
        expected: ryo_table::table::types::RowHit,
    ) -> Result<(), OperatorFault> {
        use crate::run::concepts::resources::service::{first as insert_row, membership};
        use crate::run::concepts::row_groups::schema::{DistinctRows, Occurrence};
        let kit = self.kit;
        let PairIo {
            left,
            right,
            writer,
            ..
        } = self.active_pair();
        let right_columns = cursors(right, order);
        let left_columns = all_columns(left)?;
        let mut members = DistinctRows::default();
        for row in row_numbers(right.rows())? {
            let _new_member = insert_row(&mut members, &right_columns, row);
        }
        let mut emitted = DistinctRows::default();
        kit.measure_result(
            concat!(module_path!(), stringify!(::copy_matching)).into(),
            || {
                for row in row_numbers(left.rows())? {
                    if membership(&members, &right_columns, &left_columns, row) == expected
                        && insert_row(&mut emitted, &left_columns, row) == Occurrence::First
                    {
                        selected(writer, left, &left_columns, row);
                    }
                }
                Ok(())
            },
        )
    }
}

/// Bind the name and kind mapping before the worker reads either population.
pub(crate) fn bind_set_columns(
    arguments: &crate::operator_catalog::types::SetArguments,
    inputs: &[&Shape],
) -> Result<crate::kernels::concepts::recipe::types::BoundOperation, OperatorFault> {
    let left = by_step(&arguments.written_inputs, inputs, arguments.left)?;
    let right = by_step(&arguments.written_inputs, inputs, arguments.right)?;
    let left_fields = left.as_ref();
    let right_fields = right.as_ref();
    let order = left_fields
        .iter()
        .map(|field| ordinal(right, &field.name))
        .collect::<Result<Vec<_>, _>>()?;
    if order.len() != right_fields.len()
        || left_fields.iter().zip(&order).any(|(field, &index)| {
            let Ok(offset) = usize::try_from(u32::from(index)) else {
                return true;
            };
            right_fields
                .get(offset)
                .is_none_or(|right_field| right_field.kind != field.kind)
        })
    {
        return Err(OperatorFault::ShapeMismatch);
    }
    Ok(crate::kernels::concepts::recipe::types::BoundOperation::Columns(order.into()))
}
