//! `Tables` implementation for the paired fake test table store in `tests/support/tables/fake.rs`.
use super::{Store, TestReader, TestTable, TestWriter};
use core::iter::Once;
use ryo_table::fill_writer::interface::FillWriterServicePort;
use ryo_table::stored_read::interface::StoredReadServicePort as _;
use ryo_table::table::errors::TableError;
use ryo_table::table::schema::{ColumnNumber, Shape};
use ryo_table::table::types::{
    CellKind, CellWord, Count, FileRenumbering, KeyReach, PopulationEquality, RowCount, RowNumber,
    WordBinding, WordMap, WordRenumbering,
};
use ryo_table::table_columns::interface::TableColumnsServicePort as TableColumns;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;
use std::cell::OnceCell;
use std::collections::BTreeSet;
use std::vec::IntoIter;

/// Validated fill slot holding raw table rows and an optional `WordMap` bound before reading.
#[derive(Clone)]
pub(crate) struct TestValidated {
    /// Unbound filled table rows.
    table: TestTable,
    /// Optional word translation map installed by `Tables::bind_words`.
    words: OnceCell<WordMap>,
}

/// Extracts the ordered [`CellKind`] vector for `shape`.
fn shape_kinds(shape: &Shape) -> Vec<CellKind> {
    shape.as_ref().iter().map(|col| col.kind).collect()
}

impl Tables for Store {
    type Reader<'t>
        = TestReader<'t>
    where
        Self: 't;

    fn read<'t>(&self, table: &'t Self::Table) -> Self::Reader<'t>
    where
        Self: 't,
    {
        TestReader(table)
    }

    type Prepared = Shape;
    type Writer = TestWriter;
    type Filler = TestWriter;
    type Answers = TestTable;
    type AnswerWriter = TestWriter;
    type Pieces<'t>
        = Once<TestReader<'t>>
    where
        Self: 't;
    type Validated = TestValidated;
    type DistinctKeys = IntoIter<CellWord>;

    fn prepare(&mut self, shape: &Shape) -> Self::Prepared {
        shape.clone()
    }

    fn write(&mut self, shape: &Self::Prepared, _room: RowCount) -> Self::Writer {
        TestWriter {
            kinds: shape_kinds(shape),
            columns: Vec::new(),
            rows: Vec::new(),
        }
    }

    fn write_prefix(&mut self, shape: &Shape, width: Count, rows: RowCount) -> TestWriter {
        let mut writer = self.write(shape, rows);
        writer.columns.reserve(usize::from(width));
        writer
    }
    fn write_retained(&mut self, shape: &Self::Prepared, _room: RowCount) -> Self::Writer {
        TestWriter {
            kinds: shape_kinds(shape),
            columns: Vec::new(),
            rows: Vec::new(),
        }
    }

    fn write_filled(&mut self, shape: &Self::Prepared) -> Self::Filler {
        TestWriter {
            kinds: shape_kinds(shape),
            columns: Vec::new(),
            rows: Vec::new(),
        }
    }

    fn raw<'t>(&self, slot: &'t Self::Validated) -> impl TableColumns + Copy + 't + use<'t>
    where
        Self: 't,
    {
        TestReader(&slot.table)
    }

    fn words_bound(&self, slot: &Self::Validated) -> WordBinding {
        if slot.words.get().is_some() {
            WordBinding::Bound
        } else {
            WordBinding::Unbound
        }
    }
    fn bind_words(&mut self, slot: &Self::Validated, map: WordMap) {
        let _map = slot.words.get_or_init(|| map);
    }

    fn bound(&self, slot: &Self::Validated) -> Self::Table {
        let mut rows = slot.table.rows.clone();
        if let Some(mapping) = slot.words.get() {
            for (cells, _, _) in &mut rows {
                for (cell, &kind) in cells.iter_mut().zip(slot.table.kinds.iter()) {
                    if kind == CellKind::Symbol {
                        *cell = CellWord::from(u64::from(u32::from(mapping[*cell])));
                    }
                }
            }
        }
        TestTable::from_rows(slot.table.kinds.clone(), rows)
    }

    fn distinct(&mut self, table: Self::Table) -> Self::Table {
        let mut seen = BTreeSet::new();
        let mut rows = table.rows;
        rows.retain(|row| seen.insert(row.0.clone()));
        TestTable::from_rows(table.kinds, rows)
    }

    fn each_key(&self, table: &Self::Table, column: ColumnNumber) -> Self::DistinctKeys {
        let mut seen = BTreeSet::new();
        let mut keys = Vec::new();
        for row_idx in 0_usize..table.rows.len() {
            if let Ok(raw_row) = u32::try_from(row_idx) {
                let word = table.cell(RowNumber::from(raw_row), column);
                if seen.insert(u64::from(word)) {
                    keys.push(word);
                }
            }
        }
        keys.into_iter()
    }

    fn same_rows(&self, left: &Self::Table, right: &Self::Table) -> PopulationEquality {
        if left.kinds == right.kinds && left.rows == right.rows {
            PopulationEquality::Same
        } else {
            PopulationEquality::Different
        }
    }

    fn release(&mut self, _table: Self::Table) {}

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
        pieces: &[&Self::Packed],
    ) -> Result<Self::Table, TableError> {
        let kinds = shape_kinds(shape);
        let mut rows = Vec::new();
        for piece in pieces {
            rows.extend(piece.rows.iter().cloned());
        }
        Ok(TestTable::from_rows(kinds, rows))
    }

    fn write_answers(&mut self, shape: &Self::Prepared, _room: RowCount) -> Self::AnswerWriter {
        TestWriter {
            kinds: shape_kinds(shape),
            columns: Vec::new(),
            rows: Vec::new(),
        }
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
        core::iter::once(TestReader(table))
    }

    fn reach(&self, _table: &Self::Table, _column: ColumnNumber) -> KeyReach {
        KeyReach::EveryPiece
    }
}

impl FillWriterServicePort for TestWriter {
    type Validated = TestValidated;
    fn filled(self) -> Result<Self::Validated, TableError> {
        if let Some(first) = self.columns.first() {
            if self
                .columns
                .iter()
                .any(|column| column.len() != first.len())
            {
                return Err(TableError::UnequalColumnLengths);
            }
            if !first.is_empty() && self.columns.len() != self.kinds.len() {
                return Err(TableError::WrongColumnCount {
                    filled: self.columns.len().into(),
                    shape: self.kinds.len().into(),
                });
            }
        }
        Ok(TestValidated {
            table: self.into_table(),
            words: OnceCell::new(),
        })
    }
}
