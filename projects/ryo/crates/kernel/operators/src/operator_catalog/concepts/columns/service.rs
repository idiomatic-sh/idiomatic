//! Resolve authored column names and output schemas without depending on catalog dispatch.
use super::interface::{
    ColumnCache, ColumnField as _, RowNumbers as _, ShapeColumns as _, WriteProjection as _,
};
use crate::kernels::concepts::columns::schema::{
    BoundCursors, INLINE_COLUMNS, INLINE_OPEN, OpenedColumn, Row,
};
use crate::kernels::concepts::partitions::schema::{
    GraphColumns, PartitionGroup, PartitionHash, Partitions,
};
use crate::operator_catalog::concepts::arguments::types::{OutputColumn, Side, StepInputs};
use crate::operator_catalog::concepts::columns::interface::RowWrite;
use crate::operator_catalog::concepts::tokens::types::SourceOrdinal;
use crate::operator_catalog::errors::OperatorFault;
use crate::prepare::concepts::steps::types::StepNumber;
use ryo_table::table::service::column_number;
use ryo_table::table::service::columns;
use ryo_table::{CellKind, ColumnName, Shape, ShapeColumn};
use ryo_table::{
    CellWord, ColumnNumber, ColumnRead, Count, RowCount, RowNumber, StoredRead, TableColumns,
};
use std::hash::Hasher as _;

impl<'a> super::interface::InputShapes<'a> for [&'a Shape] {
    fn primary(&self) -> Result<&'a Shape, OperatorFault> {
        self.first().copied().ok_or(OperatorFault::MissingInput)
    }
    fn sided(&self, output: &[OutputColumn]) -> Result<Shape, OperatorFault> {
        let [left, right] = self else {
            return Err(OperatorFault::MissingInput);
        };
        let selected: Result<Vec<_>, _> = output
            .iter()
            .map(|item| {
                let shape = match item.side {
                    Side::Left => left,
                    Side::Right => right,
                };
                shape
                    .named(&item.column)
                    .map(|column| item.name.field(column.kind))
            })
            .collect();
        selected.map(Shape::from)
    }
}

impl super::interface::StepLookup for StepInputs {
    fn by_step<'a>(
        &self,
        shapes: &[&'a Shape],
        step: StepNumber,
    ) -> Result<&'a Shape, OperatorFault> {
        shapes
            .get(usize::from(self.step_position(step)?))
            .copied()
            .ok_or(OperatorFault::MissingInput)
    }
    fn step_position(&self, step: StepNumber) -> Result<SourceOrdinal, OperatorFault> {
        self.0
            .iter()
            .position(|input| *input == step)
            .map(SourceOrdinal::from)
            .ok_or(OperatorFault::MissingInput)
    }
}

impl super::interface::ShapeColumns for Shape {
    fn named(&self, name: &ColumnName) -> Result<&ShapeColumn, OperatorFault> {
        columns(self)
            .iter()
            .find(|column| &column.name == name)
            .ok_or_else(|| {
                OperatorFault::NoColumnNamed(Box::new(
                    crate::operator_catalog::errors::NoColumnNamedFault {
                        name: name.clone(),
                        shape: self.clone(),
                    },
                ))
            })
    }
    fn pick(&self, names: &[ColumnName]) -> Result<Vec<ShapeColumn>, OperatorFault> {
        names.iter().map(|name| self.named(name).cloned()).collect()
    }
    fn append_fields(&self, extra: impl IntoIterator<Item = ShapeColumn>) -> Shape {
        columns(self)
            .iter()
            .cloned()
            .chain(extra)
            .collect::<Vec<_>>()
            .into()
    }
    fn ordinal(&self, name: &ColumnName) -> Result<ColumnNumber, OperatorFault> {
        self.borrowed_ordinal(name.as_ref().into())
    }
    fn borrowed_ordinal(
        &self,
        name: ryo_table::NameText<'_>,
    ) -> Result<ColumnNumber, OperatorFault> {
        column_number(self, name).map_err(|_cause| {
            OperatorFault::NoColumnNamed(Box::new(
                crate::operator_catalog::errors::NoColumnNamedFault {
                    name: <&str>::from(name).to_owned().into(),
                    shape: self.clone(),
                },
            ))
        })
    }
    fn ordinals(&self, names: &[ColumnName]) -> Result<Vec<ColumnNumber>, OperatorFault> {
        names.iter().map(|name| self.ordinal(name)).collect()
    }
}

impl super::interface::ColumnField for ColumnName {
    fn field(&self, kind: CellKind) -> ShapeColumn {
        ShapeColumn {
            name: self.clone(),
            kind,
        }
    }
}

impl<T: StoredRead> super::interface::SpanOperands for T {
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

impl super::interface::CellOrdinal for CellWord {
    fn low_ordinal<T>(self) -> T
    where
        T: From<u32>,
    {
        let [least, second, third, fourth, ..] = u64::from(self).to_le_bytes();
        T::from(u32::from_le_bytes([least, second, third, fourth]))
    }
}

impl super::interface::RowNumbers for RowCount {
    fn row_numbers(self) -> Result<impl Iterator<Item = RowNumber>, OperatorFault> {
        let length = usize::from(self);
        if length > 0 && u32::try_from(length - 1).is_err() {
            return Err(OperatorFault::ShapeMismatch);
        }
        Ok((0..=u32::MAX).take(length).map(RowNumber::from))
    }
}

impl<T: TableColumns> super::interface::ReadColumns for T {
    fn cursors(&self, ordinals: &[ColumnNumber]) -> Vec<Self::Cursor<'_>> {
        ordinals
            .iter()
            .map(|ordinal| self.column(*ordinal))
            .collect::<Vec<<Self as TableColumns>::Cursor<'_>>>()
    }
    fn all_columns(&self) -> Result<Vec<Self::Cursor<'_>>, OperatorFault> {
        check_width(self)?;
        Ok((0..=u32::MAX)
            .take(usize::from(self.width()))
            .map(|ordinal| self.column(ordinal.into()))
            .collect::<Vec<<Self as TableColumns>::Cursor<'_>>>())
    }

    fn opened_columns(&self) -> impl ColumnCache<Self::Cursor<'_>> {
        ColumnCacheService {
            reader: self,
            inline: [None; INLINE_OPEN],
            len: 0_usize.into(),
            overflow: Vec::new(),
        }
    }
}
/// Cache each physical cursor against the reader that supplied it.
struct ColumnCacheService<'a, T: TableColumns> {
    /// The sole source of cursors for this binding.
    reader: &'a T,
    /// Stack-resident entries.
    inline: [Option<OpenedColumn<T::Cursor<'a>>>; INLINE_OPEN],
    /// Populated inline slots.
    len: Count,
    /// Entries beyond the inline prefix.
    overflow: Vec<OpenedColumn<T::Cursor<'a>>>,
}

impl<'a, C: Copy, T: TableColumns<Cursor<'a> = C>> ColumnCache<C> for ColumnCacheService<'a, T> {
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

impl<W: RowWrite> super::interface::WriteProjection for W {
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

impl super::interface::PartitionIndex for Partitions {
    fn clear_partitions(&mut self) {
        self.groups.clear();
    }
    fn enter_partition(&mut self, columns: &[impl ColumnRead], row: RowNumber) -> RowNumber {
        if columns.is_empty() {
            return 0.into();
        }
        let hash = partition_hash(columns.iter().map(|column| column.at(row)));
        self.groups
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
    fn lookup_partition(
        &self,
        columns: &[impl ColumnRead],
        values: &[CellWord],
    ) -> Option<RowNumber> {
        if columns.is_empty() {
            return Some(0.into());
        }
        let hash = partition_hash(values.iter().copied());
        self.groups
            .find(hash.0, |entry| {
                entry.hash == hash
                    && columns
                        .iter()
                        .zip(values)
                        .all(|(column, value)| column.at(entry.first) == *value)
            })
            .map(|entry| entry.first)
    }
}

impl<C: ColumnRead> super::interface::PartitionOutput for GraphColumns<C> {
    fn emit_partitioned(
        &self,
        writer: &mut impl RowWrite,
        kinds: &[CellKind],
        first: RowNumber,
        origin: CellWord,
        destination: CellWord,
    ) {
        let keys = self.keys.as_ref();
        if keys.is_empty() {
            writer.row(&[origin, destination]);
            return;
        }
        let width = keys.len();
        writer.append_row(
            (width + self.endpoints.len()).into(),
            |column| {
                let index = usize::try_from(u32::from(column)).unwrap_or(usize::MAX);
                kinds.get(index).copied().unwrap_or(if index == width {
                    self.endpoints[0]
                } else {
                    self.endpoints[1]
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

/// Hashing a supplied key follows the same sequence as hashing its table row.
fn partition_hash(words: impl Iterator<Item = CellWord>) -> PartitionHash {
    let mut hash = rustc_hash::FxHasher::default();
    for word in words {
        hash.write_u64(u64::from(word));
    }
    PartitionHash(hash.finish())
}
impl<Owner: crate::operator_catalog::concepts::observation::interface::OperationInstruments>
    super::interface::FilteredRows for Owner
{
    fn copy_matching(
        &self,
        source: &impl StoredRead,
        columns: &[impl ColumnRead],
        writer: &mut impl RowWrite,
        mut keep: impl FnMut(RowNumber) -> ryo_table::RowHit,
    ) -> Result<(), OperatorFault> {
        use instrumentation::Instruments as _;
        self.operation_observer().measure_result(
            concat!(module_path!(), stringify!(::copy_matching)).into(),
            || {
                for row in source.rows().row_numbers()? {
                    if keep(row) == ryo_table::RowHit::Hit {
                        writer.selected(source, columns, row);
                    }
                }
                Ok(())
            },
        )
    }
}
