//! `Tables` implementation for the paired fake test table store in `tests/support/tables/fake.rs`.

use super::{Store, TestReader, TestTable, TestWriter};
use ryo_table::{
    CellWord, ColumnNumber, FileRenumbering, KeyReach, PopulationEquality, RowCount, Shape,
    StoredRead, TableColumns, TableError, Tables, WordMap, WordRenumbering,
};

impl Tables for Store {
    type Reader<'t>
        = TestReader
    where
        Self: 't;

    fn read<'t>(&self, _table: &'t Self::Table) -> Self::Reader<'t>
    where
        Self: 't,
    {
        TestReader
    }

    type Prepared = Shape;
    type Writer = TestWriter;
    type Filler = TestWriter;
    type Answers = TestTable;
    type AnswerWriter = TestWriter;
    type Pieces<'t>
        = core::iter::Empty<TestReader>
    where
        Self: 't;
    type Validated = TestTable;
    type DistinctKeys = core::iter::Empty<CellWord>;

    fn prepare(&mut self, shape: &Shape) -> Self::Prepared {
        shape.clone()
    }

    fn write(&mut self, _shape: &Self::Prepared, _room: RowCount) -> Self::Writer {
        TestWriter::default()
    }

    fn write_prefix(&mut self, _shape: &Self::Prepared, _source: &impl StoredRead) -> Self::Writer {
        TestWriter::default()
    }

    fn write_retained(&mut self, _shape: &Self::Prepared, _room: RowCount) -> Self::Writer {
        TestWriter::default()
    }

    fn write_filled(&mut self, _shape: &Self::Prepared) -> Self::Filler {
        TestWriter::default()
    }

    fn filled(&mut self, _fill: Self::Filler) -> Result<Self::Validated, TableError> {
        Ok(TestTable::default())
    }

    fn raw<'t>(&self, _slot: &'t Self::Validated) -> impl TableColumns + Copy + 't + use<'t>
    where
        Self: 't,
    {
        TestReader
    }

    fn bind_words(&mut self, _slot: &Self::Validated, _make: impl FnOnce() -> WordMap) {}

    fn bound(&self, _slot: &Self::Validated) -> Self::Table {
        TestTable::default()
    }

    fn distinct(&mut self, table: Self::Table) -> Self::Table {
        table
    }

    fn each_key(&self, _table: &Self::Table, _column: ColumnNumber) -> Self::DistinctKeys {
        core::iter::empty()
    }

    fn same_rows(&self, _left: &Self::Table, _right: &Self::Table) -> PopulationEquality {
        PopulationEquality::Same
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
        _shape: &Self::Prepared,
        _pieces: &[&Self::Packed],
    ) -> Result<Self::Table, TableError> {
        Ok(TestTable::default())
    }

    fn write_answers(&mut self, _shape: &Self::Prepared, _room: RowCount) -> Self::AnswerWriter {
        TestWriter::default()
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
        core::iter::empty()
    }

    fn reach(&self, _table: &Self::Table, _column: ColumnNumber) -> KeyReach {
        KeyReach::EveryPiece
    }
}
