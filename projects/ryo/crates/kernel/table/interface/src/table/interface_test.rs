//! A worker can copy a column cursor while it keeps its underlying cells borrowed.
use super::interface::TableServicePort as _;
use super::types::{RowHit, WordBinding};
use crate::answer_write::interface::AnswerWriteServicePort;
use crate::column_read::interface::ColumnReadServicePort;
use crate::fill_writer::interface::FillWriterServicePort;
use crate::pack_tables::interface::PackTablesServicePort;
use crate::row_lookup::types::IndexSpare;
use crate::stored_read::interface::StoredReadServicePort;
use crate::table::errors::TableError;
use crate::table::schema::{ColumnNumber, Shape};
use crate::table::types::{
    AnswerLocation, CellKind, CellWord, Count, DirectSlice, FileRenumbering, Half, KeyReach,
    MatchedRows, PackedColumn, PopulationEquality, RowCount, RowNumber, WordMap, WordRenumbering,
};
use crate::table_columns::interface::TableColumnsServicePort;
use crate::table_fill::interface::TableFillServicePort;
use crate::table_read::interface::TableReadServicePort;
use crate::table_write::interface::TableWriteServicePort;
use crate::tables::interface::TablesServicePort;
use crate::tables::types::WorkerShare;
use crate::worker_tables::interface::WorkerTablesServicePort;
use core::iter::Empty;
use instrumentation::Off;
use std::iter::Empty as IterEmpty;

#[derive(Clone, Copy)]
struct Cursor<'a>(&'a [CellWord]);

impl ColumnReadServicePort for Cursor<'_> {
    fn at(&self, row: RowNumber) -> CellWord {
        self.0[usize::try_from(u32::from(row)).expect("fixture ordinal")]
    }
    fn direct_slice(&self) -> DirectSlice<'_> {
        DirectSlice::Contiguous(self.0)
    }
}

#[derive(Clone, Copy)]
struct NullHandle;

#[derive(Clone, Copy)]
struct NullReader;

impl ColumnReadServicePort for NullReader {
    fn at(&self, _: RowNumber) -> CellWord {
        0.into()
    }
    fn direct_slice(&self) -> DirectSlice<'_> {
        DirectSlice::Translated
    }
}

impl StoredReadServicePort for NullReader {
    fn width(&self) -> Count {
        0.into()
    }
    fn kind(&self, _: ColumnNumber) -> CellKind {
        CellKind::Number
    }
    fn rows(&self) -> RowCount {
        0.into()
    }
    fn cell(&self, _: RowNumber, _: ColumnNumber) -> CellWord {
        0.into()
    }
}

impl TableColumnsServicePort for NullReader {
    type Cursor<'c>
        = Self
    where
        Self: 'c;
    fn column(&self, _: ColumnNumber) -> Self::Cursor<'_> {
        *self
    }
}

impl TableReadServicePort for NullReader {
    fn matching(&self, _: ColumnNumber, _: CellWord, into: &mut Vec<RowNumber>) {
        into.clear();
    }
    fn rows_of(&self, _: ColumnNumber, _: CellWord) -> MatchedRows<'_> {
        MatchedRows(&[])
    }
    fn find(&self, _: ColumnNumber, _: CellWord) -> impl Iterator<Item = RowNumber> + '_ {
        std::iter::empty()
    }
}

struct NullWriter;

impl TableFillServicePort for NullWriter {
    fn take(&mut self) -> Vec<CellWord> {
        Vec::new()
    }
    fn column(&mut self, _: Vec<CellWord>) {}
}

impl TableWriteServicePort for NullWriter {
    type Table = NullHandle;
    fn row(&mut self, _: &[CellWord]) {}
    fn column(&mut self, _: Vec<CellWord>) {}
    fn gather(
        &mut self,
        _: impl ExactSizeIterator<Item = impl Iterator<Item = CellWord>>,
        _: RowCount,
    ) {
    }
    fn append(
        &mut self,
        _: impl ExactSizeIterator<Item = impl Iterator<Item = CellWord>>,
        _: RowCount,
    ) {
    }
    fn finish(self) -> Self::Table {
        NullHandle
    }
}

impl FillWriterServicePort for NullWriter {
    type Validated = NullHandle;
    fn filled(self) -> Result<Self::Validated, TableError> {
        Ok(NullHandle)
    }
}
struct NullAnswers;

impl AnswerWriteServicePort for NullAnswers {
    type Table = NullReader;
    fn answer(&mut self, _: Box<[CellWord]>, _: AnswerLocation) {}
    fn finish(self) -> Self::Table {
        NullReader
    }
}

struct NullStore;

impl PackTablesServicePort for NullStore {
    type Table = NullHandle;
    type Packed = NullReader;
    fn packed<'a>(&self, packed: &'a Self::Packed) -> impl StoredReadServicePort + 'a + use<'a>
    where
        Self: 'a,
    {
        *packed
    }
    fn columns<'t>(&self, _: &'t Self::Table) -> impl TableColumnsServicePort + Copy + 't + use<'t>
    where
        Self: 't,
    {
        NullReader
    }
    fn pack(
        &mut self,
        _: &Self::Table,
        _: CellWord,
        _: impl IntoIterator<Item = PackedColumn, IntoIter: ExactSizeIterator>,
    ) -> Result<Self::Packed, TableError> {
        Ok(NullReader)
    }
}

impl WorkerTablesServicePort for NullStore {
    type Reader<'t>
        = NullReader
    where
        Self: 't;
    type Prepared = NullHandle;
    type Writer = NullWriter;
    type Filler = NullWriter;
    type Answers = NullReader;
    type AnswerWriter = NullAnswers;
    type Pieces<'t>
        = Empty<NullReader>
    where
        Self: 't;
    type Validated = NullHandle;
    type DistinctKeys = Empty<CellWord>;
    fn read<'t>(&self, _: &'t Self::Table) -> Self::Reader<'t>
    where
        Self: 't,
    {
        NullReader
    }
    fn prepare(&mut self, _: &Shape) -> Self::Prepared {
        NullHandle
    }
    fn write(&mut self, _: &Self::Prepared, _: RowCount) -> Self::Writer {
        NullWriter
    }
    fn write_prefix(&mut self, _: &Self::Prepared, _: Count, _: RowCount) -> Self::Writer {
        NullWriter
    }
    fn write_retained(&mut self, _: &Self::Prepared, _: RowCount) -> Self::Writer {
        NullWriter
    }
    fn write_filled(&mut self, _: &Self::Prepared) -> Self::Filler {
        NullWriter
    }

    fn raw<'t>(&self, _: &'t Self::Validated) -> impl TableColumnsServicePort + Copy + 't + use<'t>
    where
        Self: 't,
    {
        NullReader
    }
    fn words_bound(&self, _: &Self::Validated) -> WordBinding {
        WordBinding::Unbound
    }
    fn bind_words(&mut self, _: &Self::Validated, _: WordMap) {}
    fn bound(&self, _: &Self::Validated) -> Self::Table {
        NullHandle
    }
    fn distinct(&mut self, table: Self::Table) -> Self::Table {
        table
    }
    fn each_key(&self, _: &Self::Table, _: ColumnNumber) -> Self::DistinctKeys {
        core::iter::empty()
    }
    fn same_rows(&self, _: &Self::Table, _: &Self::Table) -> PopulationEquality {
        PopulationEquality::Same
    }
    fn release(&mut self, _: Self::Table) {}
    fn renumber(
        &mut self,
        packed: Self::Packed,
        _: FileRenumbering<'_>,
        _: WordRenumbering<'_>,
    ) -> Self::Packed {
        packed
    }
    fn population(
        &mut self,
        _: &Self::Prepared,
        _: &[&Self::Packed],
    ) -> Result<Self::Table, TableError> {
        Ok(NullHandle)
    }
    fn write_answers(&mut self, _: &Self::Prepared, _: RowCount) -> Self::AnswerWriter {
        NullAnswers
    }
    fn pieces<'t>(&self, _: &'t Self::Table, _: ColumnNumber, _: CellWord) -> Self::Pieces<'t>
    where
        Self: 't,
    {
        core::iter::empty()
    }
    fn reach(&self, _: &Self::Table, _: ColumnNumber) -> KeyReach {
        KeyReach::EveryPiece
    }
}

struct NullFactory;

impl TablesServicePort for NullFactory {
    type Store = NullStore;
    fn packed<'a>(&self, packed: &'a NullReader) -> impl StoredReadServicePort + 'a + use<'a>
    where
        Self: 'a,
    {
        *packed
    }
    fn worker(&self, _: WorkerShare) -> Self::Store {
        NullStore
    }
}

#[test]
fn table_ports_compose_on_one_worker() {
    let cells = [57, 83].map(CellWord::from);
    let cursor = Cursor(&cells);
    let copy = cursor;
    assert_eq!(copy.at(1.into()), cells[1]);
    assert_eq!(cursor.at(0.into()), cells[0]);

    let mut store = NullFactory.worker(WorkerShare(1.into()));
    let empty_shape = Shape::from(Vec::new());
    let prepared = store.prepare(&empty_shape);
    let mut writer = store.write(&prepared, 0.into());
    writer.row(&[]);
    let table = writer.finish();
    let reader = store.read(&table);
    assert_eq!(usize::from(reader.rows()), 0);
    assert_eq!(usize::from(reader.width()), 0);
    assert_eq!(reader.kind(0.into()), CellKind::Number);
    assert_eq!(reader.cell(0.into(), 0.into()), CellWord::from(0));
    assert_eq!(reader.column(0.into()).at(0.into()), CellWord::from(0));
    assert_eq!(reader.rows_of(0.into(), 0.into()).0, []);
    let mut rows = Vec::new();
    reader.matching(0.into(), 0.into(), &mut rows);
    assert!(matches!(
        Cursor(&[1.into()]).direct_slice(),
        DirectSlice::Contiguous([w]) if *w == 1.into()
    ));
    assert!(matches!(
        reader.column(0.into()).direct_slice(),
        DirectSlice::Translated
    ));
    assert_eq!(reader.find(0.into(), 0.into()).next(), None);

    let absent = reader
        .find(0.into(), 0.into())
        .next()
        .map_or(RowHit::Miss, |_| RowHit::Hit);
    assert_eq!(absent, RowHit::Miss);
    let packed = store
        .pack(&table, 0.into(), [PackedColumn::Constant(0.into())])
        .expect("pack");
    let renumbered = store.renumber(packed, FileRenumbering(&[]), WordRenumbering(&[]));
    let pop = store.population(&prepared, &[&renumbered]).expect("pop");
    assert_eq!(store.same_rows(&table, &pop), PopulationEquality::Same);
    assert_eq!(store.reach(&pop, 0.into()), KeyReach::EveryPiece);
    assert_eq!(store.pieces(&pop, 0.into(), 0.into()).count(), 0);
    let mut answers = store.write_answers(&prepared, 0.into());
    answers.answer(
        Box::new([]),
        AnswerLocation {
            line: Half::from(1),
            column: Half::from(1),
        },
    );
    assert_eq!(usize::from(answers.finish().rows()), 0);
    let mut filler = store.write_filled(&prepared);
    let spare = filler.take();
    TableFillServicePort::column(&mut filler, spare);
    let validated = filler.filled().expect("filled");
    assert_eq!(usize::from(store.raw(&validated).rows()), 0);

    let service = crate::factory::new(
        Off,
        crate::row_key::factory::new(Off),
        crate::row_lookup::factory::new(Off, IndexSpare::default()),
    );
    store.bind_words(&validated, {
        service.word_map(WordRenumbering(&[]), service.reserved_words(0.into()))
    });
    assert_eq!(store.words_bound(&validated), WordBinding::Unbound);
    let bound = store.bound(&validated);
    let distinct = store.distinct(bound);
    assert_eq!(store.each_key(&distinct, 0.into()).len(), 0);
    assert_eq!(usize::from(store.columns(&distinct).rows()), 0);
    let mut prefix = store.write_prefix(&prepared, renumbered.width(), renumbered.rows());
    prefix.gather(std::iter::empty::<IterEmpty<CellWord>>(), 0.into());
    prefix.append(std::iter::empty::<IterEmpty<CellWord>>(), 0.into());
    TableWriteServicePort::column(&mut prefix, Vec::new());
    let retained = store.write_retained(&prepared, 0.into()).finish();
    store.release(prefix.finish());
    store.release(retained);
    store.release(distinct);
    store.release(pop);
    store.release(table);
}

#[test]
fn default_index_state_reports_unindexed() {
    assert_eq!(
        NullReader.index_state(0.into()),
        crate::table::types::IndexState::Unindexed
    );
    assert_ne!(
        NullReader.index_state(0.into()),
        crate::table::types::IndexState::Indexed
    );
}
