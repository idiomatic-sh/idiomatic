//! `PackTables` and `Tables` implementations for the local pooled mock `Store`.
use super::{Contents, DistinctKeys, PreparedShape, Store, TestReader, TestTable, TestWriter};
use instrumentation::Instruments;
use ryo_table::fill_writer::interface::FillWriterServicePort;
use ryo_table::pack_tables::interface::PackTablesServicePort as PackTables;
use ryo_table::stored_read::interface::StoredReadServicePort as StoredRead;
use ryo_table::table::errors::TableError;
use ryo_table::table::schema::{ColumnNumber, Shape};
use ryo_table::table::types::{
    CellWord, Count, FileRenumbering, KeyReach, PackedColumn, PopulationEquality, RowCount,
    WordBinding, WordMap, WordRenumbering,
};
use ryo_table::table_columns::interface::TableColumnsServicePort as TableColumns;
use ryo_table::worker_tables::interface::WorkerTablesServicePort;
use std::cmp::Ordering;
use std::collections::BTreeSet;
use std::iter::Once;
use std::sync::Arc;

/// Compares row `left_row` of `left` against row `right_row` of `right` lexicographically in place.
fn compare_rows(left: &Contents, left_row: usize, right: &Contents, right_row: usize) -> Ordering {
    for (left_col, right_col) in left.columns.iter().zip(right.columns.iter()) {
        let ord = left_col.get(left_row).cmp(&right_col.get(right_row));
        if ord != Ordering::Equal {
            return ord;
        }
    }
    Ordering::Equal
}

/// Returns row indices of `contents` sorted lexicographically by row cells without copying cells.
fn sorted_row_order(contents: &Contents) -> Vec<usize> {
    let mut order: Vec<usize> = (0..contents.rows).collect();
    order.sort_unstable_by(|&lhs, &rhs| compare_rows(contents, lhs, contents, rhs));
    order
}

impl<I: Instruments> PackTables for Store<I> {
    type Table = TestTable;
    type Packed = TestTable;

    fn packed<'t>(&self, packed: &'t TestTable) -> impl StoredRead + 't + use<'t, I>
    where
        Self: 't,
    {
        TestReader(&packed.0)
    }
    fn columns<'t>(&self, table: &'t Self::Table) -> impl TableColumns + Copy + 't + use<'t, I>
    where
        Self: 't,
    {
        TestReader(&table.0)
    }

    fn pack(
        &mut self,
        _table: &Self::Table,
        _origin: CellWord,
        _columns: impl IntoIterator<Item = PackedColumn, IntoIter: ExactSizeIterator>,
    ) -> Result<Self::Packed, TableError> {
        super::fail_fake("PackTables::pack is not implemented in the language test fake")
    }
}

impl<I: Instruments> WorkerTablesServicePort for Store<I> {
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
        = Once<TestReader<'t>>
    where
        Self: 't;

    fn read<'t>(&self, table: &'t Self::Table) -> Self::Reader<'t>
    where
        Self: 't,
    {
        TestReader(&table.0)
    }

    fn prepare(&mut self, shape: &Shape) -> Self::Prepared {
        let mut shapes = super::lock_mutex(&self.shapes, "Tables::prepare shape mutex poisoned");
        let next = shapes.len();
        shapes.push(Arc::new(shape.clone()));
        PreparedShape(next)
    }

    fn write(&mut self, shape: &Self::Prepared, room: RowCount) -> Self::Writer {
        self.open_writer(*shape, usize::from(room))
    }

    fn write_prefix(
        &mut self,
        shape: &Self::Prepared,
        _width: Count,
        rows: RowCount,
    ) -> Self::Writer {
        self.open_writer(*shape, usize::from(rows))
    }

    fn write_retained(&mut self, shape: &Self::Prepared, room: RowCount) -> Self::Writer {
        self.open_writer(*shape, usize::from(room))
    }

    fn write_filled(&mut self, shape: &Self::Prepared) -> Self::Filler {
        self.open_writer(*shape, 0_usize)
    }

    fn raw<'t>(&self, slot: &'t Self::Validated) -> impl TableColumns + Copy + 't + use<'t, I>
    where
        Self: 't,
    {
        TestReader(&slot.0)
    }

    fn words_bound(&self, _slot: &Self::Validated) -> WordBinding {
        WordBinding::Unbound
    }
    fn bind_words(&mut self, _slot: &Self::Validated, _map: WordMap) {
        super::fail_fake("Tables::bind_words is not implemented in the language test fake")
    }

    fn bound(&self, slot: &Self::Validated) -> Self::Table {
        slot.clone()
    }

    fn distinct(&mut self, _table: Self::Table) -> Self::Table {
        super::fail_fake("Tables::distinct is not implemented in the language test fake")
    }

    fn each_key(&self, table: &Self::Table, column: ColumnNumber) -> Self::DistinctKeys {
        let ordinal = usize::try_from(u32::from(column)).unwrap_or(usize::MAX);
        assert!(
            ordinal < table.0.columns.len(),
            "Tables::each_key column {ordinal} out of bounds for width {}",
            table.0.columns.len(),
        );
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
        if left.0.shape != right.0.shape || left.0.rows != right.0.rows {
            return PopulationEquality::Different;
        }
        if left.0.columns == right.0.columns {
            return PopulationEquality::Same;
        }
        let left_order = sorted_row_order(&left.0);
        let right_order = sorted_row_order(&right.0);
        let equal = left_order
            .into_iter()
            .zip(right_order)
            .all(|(lhs, rhs)| compare_rows(&left.0, lhs, &right.0, rhs).is_eq());
        if equal {
            PopulationEquality::Same
        } else {
            PopulationEquality::Different
        }
    }

    fn release(&mut self, mut table: Self::Table) {
        if let Some(slot) = Arc::get_mut(&mut table.0) {
            if !slot.columns.is_empty() {
                let mut buffers =
                    super::lock_mutex(&self.buffers, "Tables::release buffers mutex poisoned");
                for mut column in slot.columns.drain(..) {
                    if column.capacity() > 0_usize {
                        column.clear();
                        buffers.columns.push(column);
                    }
                }
            }
            slot.rows = 0_usize;
            super::lock_mutex(&self.pool, "Tables::release pool mutex poisoned").push(table.0);
        }
    }

    fn renumber(
        &mut self,
        _packed: Self::Packed,
        _files: FileRenumbering<'_>,
        _words: WordRenumbering<'_>,
    ) -> Self::Packed {
        super::fail_fake("Tables::renumber is not implemented in the language test fake")
    }

    fn population(
        &mut self,
        _shape: &Self::Prepared,
        _pieces: &[&Self::Packed],
    ) -> Result<Self::Table, TableError> {
        super::fail_fake("Tables::population is not implemented in the language test fake")
    }

    fn write_answers(&mut self, shape: &Self::Prepared, room: RowCount) -> Self::AnswerWriter {
        self.open_writer(*shape, usize::from(room))
    }

    fn pieces<'t>(
        &self,
        _table: &'t Self::Table,
        _column: ColumnNumber,
        _key: CellWord,
    ) -> Self::Pieces<'t>
    where
        Self: 't,
    {
        super::fail_fake("Tables::pieces is not implemented in the language test fake")
    }

    fn reach(&self, _table: &Self::Table, _column: ColumnNumber) -> KeyReach {
        KeyReach::EveryPiece
    }
}

impl<I: Instruments> FillWriterServicePort for TestWriter<I> {
    type Validated = TestTable;
    fn filled(self) -> Result<Self::Validated, TableError> {
        let mut fill = self;
        let mut cols = std::mem::take(&mut fill.columns);
        let rows = cols.first().map_or(0_usize, Vec::len);
        if rows > 0_usize && cols.len() != fill.width {
            let filled = cols.len();
            fill.columns = cols;
            return Err(TableError::WrongColumnCount {
                filled: filled.into(),
                shape: fill.width.into(),
            });
        }
        if cols.iter().any(|column| column.len() != rows) {
            fill.columns = cols;
            return Err(TableError::UnequalColumnLengths);
        }
        if cols.len() > fill.width {
            let filled = cols.len();
            fill.columns = cols;
            return Err(TableError::WrongColumnCount {
                filled: filled.into(),
                shape: fill.width.into(),
            });
        }
        if rows == 0_usize && cols.len() < fill.width {
            cols.resize_with(fill.width, Vec::new);
        }
        Ok(fill.publish_table(cols, rows))
    }
}
