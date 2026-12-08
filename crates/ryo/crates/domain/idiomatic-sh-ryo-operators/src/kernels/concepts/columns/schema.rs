//! Resolve physical input columns and traverse table rows in their original order.
use crate::operator_catalog::errors::OperatorFault;
use ryo_table::table::service::column_number;
use ryo_table::{CellWord, ColumnName, ColumnNumber, RowNumber, Shape, StoredRead, TableColumns};

/// Resolve a named column against its input schema.
pub(crate) fn ordinal(shape: &Shape, name: &ColumnName) -> Result<ColumnNumber, OperatorFault> {
    borrowed_ordinal(shape, name.as_ref().into())
}

/// Look up a borrowed column spelling, owning it only when returning the missing-name diagnostic.
pub(crate) fn borrowed_ordinal(
    shape: &Shape,
    name: ryo_table::NameText<'_>,
) -> Result<ColumnNumber, OperatorFault> {
    column_number(shape, name).map_err(|_cause| OperatorFault::NoColumnNamed {
        name: <&str>::from(name).to_owned().into(),
        shape: shape.clone(),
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
pub(crate) fn cursors<'a, S>(reader: &'a S, ordinals: &[ColumnNumber]) -> Vec<S::Cursor<'a>>
where
    S: TableColumns,
{
    ordinals
        .iter()
        .map(|ordinal| reader.column(*ordinal))
        .collect::<Vec<<S as TableColumns>::Cursor<'a>>>()
}
/// Four physical cursor slots cover common scalar and composite partition keys on the stack.
const INLINE_COLUMNS: usize = 4;

/// Eight inline physical column slots cover common joins, walks and graph indices without allocating.
const INLINE_OPEN: usize = 8;

/// One physical column cursor cached for the current operator invocation.
#[derive(Clone, Copy)]
struct OpenedColumn<C> {
    /// Physical ordinal of the opened column.
    column: ColumnNumber,
    /// Borrowed reader for that column.
    cursor: C,
}

/// Deduplicate physical column bindings within one input table without allocating for common widths.
pub(crate) struct OpenedColumns<C> {
    /// Stack-resident entries for up to `INLINE_OPEN` distinct columns.
    inline: [Option<OpenedColumn<C>>; INLINE_OPEN],
    /// Number of populated inline slots.
    len: Count,
    /// Additional columns beyond the inline prefix.
    overflow: Vec<OpenedColumn<C>>,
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
pub(crate) fn open_column<'a, C, S>(
    opened: &mut OpenedColumns<C>,
    reader: &'a S,
    column: ColumnNumber,
) -> C
where
    C: Copy,
    S: TableColumns<Cursor<'a> = C>,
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
pub(crate) fn bind_columns<'a, C, S>(
    opened: &mut OpenedColumns<C>,
    reader: &'a S,
    columns: &[ColumnNumber],
) -> BoundCursors<C>
where
    C: Copy,
    S: TableColumns<Cursor<'a> = C>,
{
    bind_cursors(columns, |column| open_column(opened, reader, column))
}

/// Values bound once per physical column; wide declared keys retain their full width.
pub(crate) enum BoundCursors<C> {
    /// No partition tuple was declared.
    Empty,
    /// The first `width` entries are live.
    Short {
        /// Fixed-capacity cursor storage.
        slots: [C; INLINE_COLUMNS],
        /// Number of declared columns in the inline prefix.
        width: Count,
    },
    /// More columns than the inline representation can hold.
    Wide(Vec<C>),
}

/// Bind every declared position once, in caller order.
pub(crate) fn bind_cursors<C>(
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

impl<C> AsRef<[C]> for BoundCursors<C> {
    fn as_ref(&self) -> &[C] {
        match self {
            Self::Empty => &[],
            Self::Short { slots, width } => slots.split_at(usize::from(*width)).0,
            Self::Wide(values) => values,
        }
    }
}

/// Open the complete row in its original column order.
pub(crate) fn all_columns<S>(reader: &S) -> Result<Vec<S::Cursor<'_>>, OperatorFault>
where
    S: TableColumns,
{
    check_width(reader)?;
    Ok((0..=u32::MAX)
        .take(usize::from(reader.width()))
        .map(|ordinal| reader.column(ordinal.into()))
        .collect::<Vec<<S as TableColumns>::Cursor<'_>>>())
}
/// Reject any physical column that could not be addressed by a `ColumnNumber`.
pub(crate) fn check_width(reader: &impl StoredRead) -> Result<(), OperatorFault> {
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

use ryo_table::{CellKind, ColumnRead, Count, RowCount, TableWrite};

/// A writer can obtain each output value directly from its source without a separately owned row.
pub(crate) fn append(
    writer: &mut impl TableWrite,
    width: Count,
    kind: impl Fn(ColumnNumber) -> CellKind,
    value: impl Fn(ColumnNumber) -> CellWord,
) {
    writer.append(&Row { width, kind, value });
}

/// Forward an original row directly to the store, including its zero-column multiplicity.
pub(crate) fn selected(
    writer: &mut impl TableWrite,
    source: &impl StoredRead,
    columns: &[impl ColumnRead],
    row: RowNumber,
) {
    append(
        writer,
        source.width(),
        |column| source.kind(column),
        |column| column_value(columns, column, row),
    );
}

/// Append one computed field to a borrowed source row without materializing its prefix.
pub(crate) fn with_field(
    writer: &mut impl TableWrite,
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
    writer: &mut impl TableWrite,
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
    append(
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

/// Short-lived view for one result. A zero-width view still has one row.
struct Row<K, V> {
    /// Number of columns in the result.
    width: Count,
    /// Logical kind at each output ordinal.
    kind: K,
    /// Value at each output ordinal.
    value: V,
}

impl<K, V> StoredRead for Row<K, V>
where
    K: Fn(ColumnNumber) -> CellKind,
    V: Fn(ColumnNumber) -> CellWord,
{
    fn width(&self) -> Count {
        self.width
    }
    fn rows(&self) -> RowCount {
        1.into()
    }
    fn kind(&self, column: ColumnNumber) -> CellKind {
        (self.kind)(column)
    }
    fn cell(&self, _: RowNumber, column: ColumnNumber) -> CellWord {
        (self.value)(column)
    }
}

/// A single-row column cursor.
struct Single<'a, V> {
    /// Read the original row only when the consumer asks for its value.
    read: &'a V,
    /// Projected source column.
    column: ColumnNumber,
}
impl<V> Copy for Single<'_, V> {}
impl<V> Clone for Single<'_, V> {
    fn clone(&self) -> Self {
        *self
    }
}
impl<V> ColumnRead for Single<'_, V>
where
    V: Fn(ColumnNumber) -> CellWord,
{
    fn at(&self, _: RowNumber) -> CellWord {
        (self.read)(self.column)
    }
}
impl<K, V> TableColumns for Row<K, V>
where
    K: Fn(ColumnNumber) -> CellKind,
    V: Fn(ColumnNumber) -> CellWord,
{
    type Cursor<'a>
        = Single<'a, V>
    where
        Self: 'a;
    fn column(&self, column: ColumnNumber) -> Self::Cursor<'_> {
        Single {
            read: &self.value,
            column,
        }
    }
}
