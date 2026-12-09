//! `PackTables` and `Tables` implementations for the local pooled mock `Store`.

use super::{DistinctKeys, PreparedShape, Store, TestReader, TestTable, TestWriter};
use instrumentation::Instruments;
use ryo_table::{
    CellWord, ColumnNumber, FileRenumbering, KeyReach, PackTables, PackedColumn,
    PopulationEquality, RowCount, Shape, StoredRead, TableColumns, TableError, WordMap,
    WordRenumbering,
};
use std::collections::BTreeSet;
use std::sync::Arc;

impl<I: Instruments> PackTables for Store<I> {
    type Table = TestTable;
    type Packed = TestTable;

    fn columns<'t>(&self, table: &'t Self::Table) -> impl TableColumns + Copy + 't + use<'t, I>
    where
        Self: 't,
    {
        TestReader(&table.0)
    }

    fn pack(
        &mut self,
        table: &Self::Table,
        _origin: CellWord,
        _columns: impl IntoIterator<Item = PackedColumn, IntoIter: ExactSizeIterator>,
    ) -> Result<Self::Packed, TableError> {
        Ok(table.clone())
    }
}

impl<I: Instruments> ryo_table::Tables for Store<I> {
    type Reader<'t>
        = TestReader<'t>
    where
        Self: 't;
    type Prepared = PreparedShape;
    type Writer = TestWriter<I>;
    type Filler = TestWriter<I>;
    type Validated = TestTable;
    type Answers = TestTable;
    type AnswerWriter = TestWriter<I>;
    type DistinctKeys = DistinctKeys;
    type Pieces<'t>
        = std::iter::Once<TestReader<'t>>
    where
        Self: 't;

    fn read<'t>(&self, table: &'t Self::Table) -> Self::Reader<'t>
    where
        Self: 't,
    {
        TestReader(&table.0)
    }

    fn prepare(&mut self, shape: &Shape) -> Self::Prepared {
        let id = if let Ok(mut shapes) = self.shapes.lock() {
            let next = shapes.len();
            shapes.push(Arc::new(shape.clone()));
            next
        } else {
            0_usize
        };
        PreparedShape(id)
    }

    fn write(&mut self, shape: &Self::Prepared, room: RowCount) -> Self::Writer {
        self.open_writer(*shape, usize::from(room))
    }

    fn write_prefix(&mut self, shape: &Self::Prepared, source: &impl StoredRead) -> Self::Writer {
        self.open_writer(*shape, usize::from(source.rows()))
    }

    fn write_retained(&mut self, shape: &Self::Prepared, room: RowCount) -> Self::Writer {
        self.open_writer(*shape, usize::from(room))
    }

    fn write_filled(&mut self, shape: &Self::Prepared) -> Self::Filler {
        self.open_writer(*shape, 0_usize)
    }

    fn filled(&mut self, mut fill: Self::Filler) -> Result<Self::Validated, TableError> {
        let mut cols = std::mem::take(&mut fill.columns);
        if cols.is_empty() {
            cols.resize_with(fill.width, Vec::new);
        }
        if cols.len() != fill.width {
            let filled = cols.len();
            if let Ok(mut pool) = self.pool.lock() {
                pool.recycle_columns(cols);
            }
            return Err(TableError::WrongColumnCount {
                filled: filled.into(),
                shape: fill.width.into(),
            });
        }
        let rows = cols.first().map_or(0_usize, Vec::len);
        if cols.iter().any(|column| column.len() != rows) {
            if let Ok(mut pool) = self.pool.lock() {
                pool.recycle_columns(cols);
            }
            return Err(TableError::UnequalColumnLengths);
        }
        Ok(fill.publish_table(cols, rows))
    }

    fn raw<'t>(&self, slot: &'t Self::Validated) -> impl TableColumns + Copy + 't + use<'t, I>
    where
        Self: 't,
    {
        TestReader(&slot.0)
    }

    fn bind_words(&mut self, _slot: &Self::Validated, _make: impl FnOnce() -> WordMap) {}

    fn bound(&self, slot: &Self::Validated) -> Self::Table {
        slot.clone()
    }

    fn distinct(&mut self, table: Self::Table) -> Self::Table {
        table
    }

    fn each_key(&self, table: &Self::Table, column: ColumnNumber) -> Self::DistinctKeys {
        let ordinal = usize::try_from(u32::from(column)).unwrap_or(usize::MAX);
        let unique: BTreeSet<CellWord> = table
            .0
            .columns
            .get(ordinal)
            .into_iter()
            .flat_map(|col| col.iter().copied())
            .collect();
        let values: Arc<[CellWord]> = unique.into_iter().collect::<Vec<_>>().into();
        DistinctKeys {
            values,
            offset: 0_usize,
        }
    }

    fn same_rows(&self, left: &Self::Table, right: &Self::Table) -> PopulationEquality {
        if left.0.shape == right.0.shape
            && left.0.rows == right.0.rows
            && left.0.columns == right.0.columns
        {
            PopulationEquality::Same
        } else {
            PopulationEquality::Different
        }
    }

    fn release(&mut self, mut table: Self::Table) {
        if let Some(slot) = Arc::get_mut(&mut table.0) {
            let cols = std::mem::take(&mut slot.columns);
            slot.rows = 0_usize;
            if let Ok(mut pool) = self.pool.lock() {
                pool.recycle_columns(cols);
                pool.table_pool.push(table.0);
            }
        }
    }

    fn renumber(
        &mut self,
        packed: Self::Packed,
        _files: FileRenumbering<'_>,
        _words: WordRenumbering<'_>,
    ) -> Self::Packed {
        packed
    }

    fn population(
        &mut self,
        shape: &Self::Prepared,
        _pieces: &[&Self::Packed],
    ) -> Result<Self::Table, TableError> {
        let mut writer = self.open_writer(*shape, 0_usize);
        let cols = vec![Vec::new(); writer.width];
        Ok(writer.publish_table(cols, 0_usize))
    }

    fn write_answers(&mut self, shape: &Self::Prepared, room: RowCount) -> Self::AnswerWriter {
        self.open_writer(*shape, usize::from(room))
    }

    fn pieces<'t>(
        &self,
        table: &'t Self::Table,
        _column: ColumnNumber,
        _key: CellWord,
    ) -> Self::Pieces<'t>
    where
        Self: 't,
    {
        std::iter::once(TestReader(&table.0))
    }

    fn reach(&self, _table: &Self::Table, _column: ColumnNumber) -> KeyReach {
        KeyReach::EveryPiece
    }
}
