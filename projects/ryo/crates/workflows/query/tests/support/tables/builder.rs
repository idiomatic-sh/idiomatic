//! `Tables` implementation for the paired fake test table store in `tests/support/tables/fake.rs`.

use super::{Store, TestReader, TestTable, TestWriter};
use ryo_table::table::service::{columns as shape_columns, run_word};
use ryo_table::{table::{types::{CellKind, CellWord, FileRenumbering, KeyReach, PopulationEquality, RowCount, RowNumber, WordMap, WordRenumbering}, schema::{ColumnNumber, Shape}, errors::TableError}, stored_read::interface::StoredReadServicePort as StoredRead, table_columns::interface::TableColumnsServicePort as TableColumns, worker_tables::interface::WorkerTablesServicePort as Tables};
use std::cell::OnceCell;
use std::collections::BTreeSet;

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
    shape_columns(shape).iter().map(|col| col.kind).collect()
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
        = core::iter::Once<TestReader<'t>>
    where
        Self: 't;
    type Validated = TestValidated;
    type DistinctKeys = std::vec::IntoIter<CellWord>;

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

    fn write_prefix(&mut self, shape: &Self::Prepared, source: &impl StoredRead) -> Self::Writer {
        let mut writer = TestWriter {
            kinds: shape_kinds(shape),
            columns: Vec::new(),
            rows: Vec::new(),
        };
        let row_total = usize::from(source.rows());
        let width = usize::from(source.width());
        for row_idx in 0_usize..row_total {
            if let Ok(raw_row) = u32::try_from(row_idx) {
                let row = RowNumber::from(raw_row);
                let cells: Vec<CellWord> = (0_usize..width)
                    .filter_map(|col_idx| u32::try_from(col_idx).ok())
                    .map(|raw_col| source.cell(row, ColumnNumber::from(raw_col)))
                    .collect();
                writer.rows.push((cells, 0_u32, 0_u32));
            }
        }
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

    fn filled(&mut self, fill: Self::Filler) -> Result<Self::Validated, TableError> {
        Ok(TestValidated {
            table: fill.into_table(),
            words: OnceCell::new(),
        })
    }

    fn raw<'t>(&self, slot: &'t Self::Validated) -> impl TableColumns + Copy + 't + use<'t>
    where
        Self: 't,
    {
        TestReader(&slot.table)
    }

    fn bind_words(&mut self, slot: &Self::Validated, make: impl FnOnce() -> WordMap) {
        if !slot.table.rows.is_empty() && slot.table.kinds.contains(&CellKind::Symbol) {
            let _map = slot.words.get_or_init(make);
        }
    }

    fn bound(&self, slot: &Self::Validated) -> Self::Table {
        let mut rows = slot.table.rows.clone();
        if let Some(mapping) = slot.words.get() {
            for (cells, _, _) in &mut rows {
                for (cell, &kind) in cells.iter_mut().zip(slot.table.kinds.iter()) {
                    if kind == CellKind::Symbol {
                        *cell = run_word(mapping, *cell);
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
