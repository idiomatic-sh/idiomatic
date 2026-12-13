//! Row and single-row column cursor trait implementations.
use super::schema::{
    BoundCursors, INLINE_COLUMNS, INLINE_OPEN, OpenedColumn, OpenedColumns, ProjectedColumn,
};
use super::schema::{Pick, Row, Single};
use crate::operator_catalog::collections::operators::ordered_match::types::BoundInput;
use crate::operator_catalog::concepts::arguments::types::OutputColumn;
use crate::operator_catalog::concepts::arguments::types::Side;
use crate::operator_catalog::concepts::column_cache::interface::ColumnCache;
use crate::operator_catalog::concepts::columns::interface::RowWrite;
use crate::operator_catalog::concepts::shape_columns::interface::ShapeColumns as _;
use crate::operator_catalog::errors::OperatorFault;
use ryo_table::{
    CellKind, CellWord, ColumnNumber, ColumnRead, Count, RowCount, RowNumber, StoredRead,
    TableColumns,
};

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

impl<V> ColumnRead for Single<'_, V>
where
    V: Fn(ColumnNumber) -> CellWord,
{
    fn at(&self, _: RowNumber) -> CellWord {
        (self.read)(self.column)
    }
    fn direct_slice(&self) -> ryo_table::DirectSlice<'_> {
        ryo_table::DirectSlice::Translated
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

impl<Owner: crate::operator_catalog::concepts::observation::interface::OperationInstruments>
    super::interface::OrderedProjection for Owner
{
    fn bind_projection<'a, Rows>(
        &self,
        left: &mut BoundInput<'a, Rows>,
        right: &mut BoundInput<'a, Rows>,
        output: &[OutputColumn],
    ) -> Result<Vec<ProjectedColumn<Rows::Cursor<'a>>>, OperatorFault>
    where
        Rows: TableColumns,
    {
        use instrumentation::Instruments as _;
        self.operation_observer().measure_result(
            concat!(module_path!(), stringify!(::bind_projection)).into(),
            || {
                let mut picks = Vec::with_capacity(output.len());
                for column in output {
                    let (kind, source) = match column.side {
                        Side::Left => {
                            let at = left.shape.ordinal(&column.column)?;
                            (
                                left.columns.reader().kind(at),
                                Pick::Left(left.columns.open_column(at)),
                            )
                        }
                        Side::Right => {
                            let at = right.shape.ordinal(&column.column)?;
                            (
                                right.columns.reader().kind(at),
                                Pick::Right(right.columns.open_column(at)),
                            )
                        }
                    };
                    picks.push(ProjectedColumn { kind, source });
                }
                Ok(picks)
            },
        )
    }
}

impl<T: StoredRead> crate::operator_catalog::concepts::span_operands::interface::SpanOperands
    for T
{
    fn require_spans<const N: usize>(
        &self,
        operands: [ColumnNumber; N],
    ) -> Result<(), OperatorFault> {
        let width = usize::from(self.width());
        for index in operands {
            if usize::try_from(u32::from(index)).unwrap_or(usize::MAX) >= width {
                return Err(OperatorFault::NoSuchColumn { index });
            }
        }
        if operands
            .iter()
            .any(|&index| self.kind(index) != CellKind::Span)
        {
            return Err(OperatorFault::ShapeMismatch);
        }
        Ok(())
    }
}

impl crate::operator_catalog::concepts::cell_ordinal::interface::CellOrdinal for CellWord {
    fn low_ordinal<T>(self) -> T
    where
        T: From<u32>,
    {
        let [least, second, third, fourth, ..] = u64::from(self).to_le_bytes();
        T::from(u32::from_le_bytes([least, second, third, fourth]))
    }
}

impl crate::operator_catalog::concepts::row_numbers::interface::RowNumbers for RowCount {
    fn row_numbers(self) -> Result<impl Iterator<Item = RowNumber>, OperatorFault> {
        let length = usize::from(self);
        if length > 0 && u32::try_from(length - 1).is_err() {
            return Err(OperatorFault::ShapeMismatch);
        }
        Ok((0..=u32::MAX).take(length).map(RowNumber::from))
    }
}

impl<T: TableColumns> crate::operator_catalog::concepts::read_columns::interface::ReadColumns
    for T
{
    fn cursors(&self, ordinals: &[ColumnNumber]) -> Vec<Self::Cursor<'_>> {
        ordinals
            .iter()
            .map(|ordinal| self.column(*ordinal))
            .collect::<Vec<<T as TableColumns>::Cursor<'_>>>()
    }
    fn all_columns(&self) -> Result<Vec<Self::Cursor<'_>>, OperatorFault> {
        check_width(self)?;
        Ok((0..=u32::MAX)
            .take(usize::from(self.width()))
            .map(|ordinal| self.column(ordinal.into()))
            .collect::<Vec<<T as TableColumns>::Cursor<'_>>>())
    }

    fn opened_columns(&self) -> OpenedColumns<'_, Self> {
        OpenedColumns {
            reader: self,
            inline: [None; INLINE_OPEN],
            len: 0_usize.into(),
            overflow: Vec::new(),
        }
    }
}

impl<'a, C: Copy, T: TableColumns<Cursor<'a> = C>> ColumnCache<C> for OpenedColumns<'a, T> {
    type Reader = T;
    fn reader(&self) -> &T {
        self.reader
    }
    fn open_column(&mut self, column: ColumnNumber) -> C {
        let used = usize::from(self.len);
        for entry in self.inline.iter().take(used).flatten() {
            if entry.column == column {
                return entry.cursor;
            }
        }
        if let Some(entry) = self.overflow.iter().find(|entry| entry.column == column) {
            return entry.cursor;
        }
        let cursor = self.reader.column(column);
        let entry = OpenedColumn { column, cursor };
        if let Some(slot) = self.inline.get_mut(used) {
            *slot = Some(entry);
            self.len = (used + 1).into();
        } else {
            self.overflow.push(entry);
        }
        cursor
    }
    fn bind_columns(&mut self, columns: &[ColumnNumber]) -> BoundCursors<C> {
        bind_cursors(columns, |column| self.open_column(column))
    }
}

impl<W: RowWrite> crate::operator_catalog::concepts::write_projection::interface::WriteProjection
    for W
{
    fn append_row(
        &mut self,
        width: Count,
        kind: impl Fn(ColumnNumber) -> CellKind,
        value: impl Fn(ColumnNumber) -> CellWord,
    ) {
        self.append(&Row { width, kind, value });
    }
    fn selected(&mut self, source: &impl StoredRead, columns: &[impl ColumnRead], row: RowNumber) {
        self.append_row(
            source.width(),
            |column| source.kind(column),
            |column| column_value(columns, column, row),
        );
    }
    fn with_field(
        &mut self,
        source: &impl StoredRead,
        columns: &[impl ColumnRead],
        at: RowNumber,
        field: CellKind,
        word: CellWord,
    ) {
        self.with_fields(source, columns, at, 1.into(), |_| field, |_| word);
    }
    fn with_fields(
        &mut self,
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
        self.append_row(
            (prefix + usize::from(suffix)).into(),
            |column| extra(column).map_or_else(|| source.kind(column), &kind),
            |column| extra(column).map_or_else(|| column_value(columns, column, at), &value),
        );
    }
}

/// Reject any physical column that could not be addressed by a `ColumnNumber`.
fn check_width(reader: &impl StoredRead) -> Result<(), OperatorFault> {
    u32::try_from(usize::from(reader.width()).saturating_sub(1))
        .map(|_| ())
        .map_err(|_cause| OperatorFault::ShapeMismatch)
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

/// The output schema only asks for positions present in the bound prefix.
fn column_value(columns: &[impl ColumnRead], column: ColumnNumber, row: RowNumber) -> CellWord {
    let index = usize::try_from(u32::from(column)).unwrap_or(usize::MAX);
    core::ops::Index::index(columns, index).at(row)
}
