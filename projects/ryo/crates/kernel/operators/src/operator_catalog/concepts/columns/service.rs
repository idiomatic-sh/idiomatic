//! Resolve authored column names and output schemas without depending on catalog dispatch.
use super::interface::{ColumnsServicePort, PairIo};
use super::schema::RowNumbers;
use crate::kernels::concepts::columns::schema::{
    BoundCursors, INLINE_COLUMNS, OpenedColumn, OpenedColumns, Row,
};
use crate::kernels::concepts::partitions::schema::{
    GraphColumns, PartitionGroup, PartitionHash, Partitions,
};
use crate::operator_catalog::concepts::column_access::interface::ColumnAccessServicePort;
use crate::operator_catalog::concepts::column_resolution::interface::ColumnResolutionServicePort;
use crate::operator_catalog::concepts::columns::interface::RowWriteServicePort;
use crate::operator_catalog::concepts::ordered_match_groups::interface::OrderedMatchGroupsServicePort;
use crate::operator_catalog::concepts::partition_keys::interface::PartitionKeysServicePort;
use crate::operator_catalog::concepts::row_output::interface::RowOutputServicePort;
use crate::operator_catalog::errors::{NoColumnNamedFault, OperatorFault};
use crate::run::concepts::row_groups::interface::RowGroupsServicePort;
use crate::run::concepts::row_groups::schema::AggregateCount;
use crate::run::concepts::row_groups::schema::{DistinctRows, Occurrence};
use core::ops::Index;
use instrumentation::Instruments;
use rustc_hash::FxHasher;
use ryo_table::column_read::interface::ColumnReadServicePort as ColumnRead;
use ryo_table::table::schema::{ColumnNumber, Shape};
use ryo_table::table::types::{
    CellKind, CellWord, ColumnName, Count, NameText, RowCount, RowHit, RowNumber, ShapeColumn,
};
use ryo_table::table_columns::interface::TableColumnsServicePort as TableColumns;
use std::hash::Hasher as _;

impl ColumnResolutionServicePort for Shape {
    fn named(&self, name: &ColumnName) -> Result<&ShapeColumn, OperatorFault> {
        self.as_ref()
            .iter()
            .find(|column| &column.name == name)
            .ok_or_else(|| {
                OperatorFault::NoColumnNamed(Box::new(NoColumnNamedFault {
                    name: name.clone(),
                    shape: self.clone(),
                }))
            })
    }
    fn pick(&self, names: &[ColumnName]) -> Result<Vec<ShapeColumn>, OperatorFault> {
        names.iter().map(|name| self.named(name).cloned()).collect()
    }
    fn with_columns(&self, extra: impl IntoIterator<Item = ShapeColumn>) -> Shape {
        self.as_ref()
            .iter()
            .cloned()
            .chain(extra)
            .collect::<Vec<_>>()
            .into()
    }
    fn ordinal(&self, name: &ColumnName) -> Result<ColumnNumber, OperatorFault> {
        self.borrowed_ordinal(name.as_ref().into())
    }
    fn borrowed_ordinal(&self, name: NameText<'_>) -> Result<ColumnNumber, OperatorFault> {
        ColumnNumber::try_from((self, name)).map_err(|_cause| {
            OperatorFault::NoColumnNamed(Box::new(NoColumnNamedFault {
                name: <&str>::from(name).to_owned().into(),
                shape: self.clone(),
            }))
        })
    }
    fn ordinals(&self, names: &[ColumnName]) -> Result<Vec<ColumnNumber>, OperatorFault> {
        names.iter().map(|name| self.ordinal(name)).collect()
    }
}

/// Reject any physical column that could not be addressed by a `ColumnNumber`.
fn check_width(width: Count) -> Result<(), OperatorFault> {
    u32::try_from(usize::from(width).saturating_sub(1))
        .map(|_| ())
        .map_err(|_cause| OperatorFault::ShapeMismatch)
}

/// The output schema only asks for positions present in the bound prefix.
fn column_value(columns: &[impl ColumnRead], column: ColumnNumber, row: RowNumber) -> CellWord {
    let index = usize::try_from(u32::from(column)).unwrap_or(usize::MAX);
    Index::index(columns, index).at(row)
}

impl<C: ColumnRead> PartitionKeysServicePort for BoundCursors<C> {
    fn enter_partition(&self, partitions: &mut Partitions, row: RowNumber) -> RowNumber {
        let columns = self.as_ref();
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

    fn lookup_partition(&self, partitions: &Partitions, values: &[CellWord]) -> Option<RowNumber> {
        let columns = self.as_ref();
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
}
/// Hashing a supplied key follows the same sequence as hashing its table row.
fn partition_hash(words: impl Iterator<Item = CellWord>) -> PartitionHash {
    let mut hash = FxHasher::default();
    for word in words {
        hash.write_u64(u64::from(word));
    }
    PartitionHash(hash.finish())
}

/// A single invocation over two independent column providers.
pub(super) struct ColumnsService<'a, I, M, G, L, R, W, const N: usize> {
    /// Recorder installed on the selected match worker.
    kit: &'a I,
    /// Ordered matching operations for these columns.
    matcher: &'a M,
    /// Membership and duplicate checks.
    groups: &'a G,
    /// Primary row stream.
    left: &'a L,
    /// Indexable or column-only right input.
    right: &'a R,
    /// Additional traversal readers, if required.
    related: [&'a R; N],
    /// Exclusive output sink for the step.
    writer: &'a mut W,
}
impl<'a, I, M, G, L, R, W, const N: usize> ColumnsService<'a, I, M, G, L, R, W, N>
where
    I: Instruments,
{
    /// Bind all sources before any cursor is opened.
    pub(super) fn new(
        kit: &'a I,
        matcher: &'a M,
        groups: &'a G,
        left: &'a L,
        right: &'a R,
        related: [&'a R; N],
        writer: &'a mut W,
    ) -> Self {
        Self {
            kit,
            matcher,
            groups,
            left,
            right,
            related,
            writer,
        }
    }
}
impl<'a, I, M, G, L, R, W, const N: usize> ColumnsServicePort<'a, N>
    for ColumnsService<'a, I, M, G, L, R, W, N>
where
    I: Instruments,
    M: OrderedMatchGroupsServicePort,
    G: RowGroupsServicePort,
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
    fn active_pair(&mut self) -> PairIo<'a, '_, L, R, W, N> {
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
        expected: RowHit,
    ) -> Result<(), OperatorFault> {
        let kit = self.kit;
        let groups = self.groups;
        let PairIo {
            left,
            right,
            writer,
            ..
        } = self.active_pair();
        let right_columns = right.cursors(order);
        let left_columns = left.all_columns()?;
        let mut members = DistinctRows::default();
        for row in RowNumbers::try_from(right.rows())? {
            let _new_member = groups.first(&mut members, &right_columns, row);
        }
        let mut emitted = DistinctRows::default();
        kit.measure_result(
            concat!(module_path!(), stringify!(::copy_matching)).into(),
            || {
                for row in RowNumbers::try_from(left.rows())? {
                    if groups.membership(&members, &right_columns, &left_columns, row) == expected
                        && groups.first(&mut emitted, &left_columns, row) == Occurrence::First
                    {
                        RowWriteServicePort::append(writer, &left.selected(&left_columns, row));
                    }
                }
                Ok(())
            },
        )
    }
}

/// Borrow one row without owning a buffer, even at zero width.
fn projected_row(
    width: Count,
    kind: impl Fn(ColumnNumber) -> CellKind,
    value: impl Fn(ColumnNumber) -> CellWord,
) -> impl TableColumns {
    Row { width, kind, value }
}

impl<T: TableColumns> ColumnAccessServicePort for T {
    fn cursors(&self, ordinals: &[ColumnNumber]) -> Vec<Self::Cursor<'_>> {
        ordinals
            .iter()
            .map(|ordinal| self.column(*ordinal))
            .collect::<Vec<<T as TableColumns>::Cursor<'_>>>()
    }
    fn open_column<'a>(
        &'a self,
        opened: &mut OpenedColumns<Self::Cursor<'a>>,
        column: ColumnNumber,
    ) -> Self::Cursor<'a> {
        let used = usize::from(opened.len);
        for entry in opened.inline.iter().take(used).flatten() {
            if entry.column == column {
                return entry.cursor;
            }
        }
        if let Some(entry) = opened.overflow.iter().find(|entry| entry.column == column) {
            return entry.cursor;
        }
        let cursor = self.column(column);
        let entry = OpenedColumn { column, cursor };
        if let Some(slot) = opened.inline.get_mut(used) {
            *slot = Some(entry);
            opened.len = (used + 1).into();
        } else {
            opened.overflow.push(entry);
        }
        cursor
    }
    fn bind_columns<'a>(
        &'a self,
        opened: &mut OpenedColumns<Self::Cursor<'a>>,
        columns: &[ColumnNumber],
    ) -> BoundCursors<Self::Cursor<'a>> {
        let mut open = |column| self.open_column(opened, column);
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
    fn all_columns(&self) -> Result<Vec<Self::Cursor<'_>>, OperatorFault> {
        let width = self.width();
        check_width(width)?;
        Ok((0..=u32::MAX)
            .take(usize::from(width))
            .map(|ordinal| self.column(ordinal.into()))
            .collect::<Vec<<T as TableColumns>::Cursor<'_>>>())
    }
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
    fn with_count(
        &self,
        first: RowNumber,
        keys: &[ColumnNumber],
        cursors: &[Self::Cursor<'_>],
        digest: Option<CellWord>,
        count: RowCount,
    ) -> impl TableColumns {
        debug_assert_eq!(keys.len(), cursors.len(), "one cursor per group key");
        let index = |column: ColumnNumber| usize::try_from(u32::from(column)).unwrap_or(usize::MAX);
        let count = CellWord::from(AggregateCount(count));
        projected_row(
            (keys.len() + 1 + usize::from(digest.is_some())).into(),
            move |field| {
                keys.get(index(field))
                    .map_or(CellKind::Number, |&column| self.kind(column))
            },
            move |field| {
                let at = index(field);
                match cursors.get(at) {
                    Some(column) => column.at(first),
                    None if at == keys.len() => digest.unwrap_or(count),
                    None => count,
                }
            },
        )
    }
    fn selected(&self, columns: &[Self::Cursor<'_>], row: RowNumber) -> impl TableColumns {
        projected_row(
            self.width(),
            move |column| self.kind(column),
            move |column| column_value(columns, column, row),
        )
    }
    fn with_field(
        &self,
        columns: &[Self::Cursor<'_>],
        at: RowNumber,
        field: CellKind,
        word: CellWord,
    ) -> impl TableColumns {
        self.with_fields(columns, at, 1.into(), move |_| field, move |_| word)
    }
    fn with_fields(
        &self,
        columns: &[Self::Cursor<'_>],
        at: RowNumber,
        suffix: Count,
        kind: impl Fn(Count) -> CellKind,
        value: impl Fn(Count) -> CellWord,
    ) -> impl TableColumns {
        let prefix = usize::from(self.width());
        let extra = move |column: ColumnNumber| {
            usize::try_from(u32::from(column))
                .unwrap_or(usize::MAX)
                .checked_sub(prefix)
                .map(Count::from)
        };
        projected_row(
            (prefix + usize::from(suffix)).into(),
            move |column| extra(column).map_or_else(|| self.kind(column), &kind),
            move |column| extra(column).map_or_else(|| column_value(columns, column, at), &value),
        )
    }
}

impl<W: RowWriteServicePort> RowOutputServicePort for W {
    fn append_row(
        &mut self,
        width: Count,
        kind: impl Fn(ColumnNumber) -> CellKind,
        value: impl Fn(ColumnNumber) -> CellWord,
    ) {
        self.append(&projected_row(width, kind, value));
    }
    fn emit_partitioned<C>(
        &mut self,
        columns: &GraphColumns<C>,
        kinds: &[CellKind],
        first: RowNumber,
        origin: CellWord,
        destination: CellWord,
    ) where
        C: ColumnRead,
    {
        let keys = columns.keys.as_ref();
        if keys.is_empty() {
            self.row(&[origin, destination]);
            return;
        }
        let width = keys.len();
        self.append_row(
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
}
