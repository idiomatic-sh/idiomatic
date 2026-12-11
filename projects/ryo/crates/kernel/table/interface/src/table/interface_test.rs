//! A worker can copy a column cursor while it keeps its underlying cells borrowed.
use crate::{
    AnswerLocation, AnswerWrite, CellKind, CellWord, ColumnNumber, ColumnRead, Count,
    FileRenumbering, Half, KeyReach, MatchedRows, PackTables, PackedColumn, PopulationEquality,
    RowCount, RowHit, RowNumber, Shape, StoreFactory, StoredRead, TableColumns, TableError,
    TableFill, TableRead, TableWrite, Tables, WordMap, WordRenumbering, WorkerShare,
};

#[derive(Clone, Copy)]
struct Cursor<'a>(&'a [CellWord]);

impl ColumnRead for Cursor<'_> {
    fn at(&self, row: RowNumber) -> CellWord {
        self.0[usize::try_from(u32::from(row)).expect("fixture ordinal")]
    }
    fn direct_slice(&self) -> crate::DirectSlice<'_> {
        crate::DirectSlice::Contiguous(self.0)
    }
}

#[derive(Clone, Copy)]
struct NullHandle;

#[derive(Clone, Copy)]
struct NullReader;

impl ColumnRead for NullReader {
    fn at(&self, _: RowNumber) -> CellWord {
        0.into()
    }
    fn direct_slice(&self) -> crate::DirectSlice<'_> {
        crate::DirectSlice::Translated
    }
}

impl StoredRead for NullReader {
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

impl TableColumns for NullReader {
    type Cursor<'c>
        = Self
    where
        Self: 'c;
    fn column(&self, _: ColumnNumber) -> Self::Cursor<'_> {
        *self
    }
}

impl TableRead for NullReader {
    fn matching(&self, _: ColumnNumber, _: CellWord, into: &mut Vec<RowNumber>) {
        into.clear();
    }
    fn rows_of(&self, _: ColumnNumber, _: CellWord) -> MatchedRows<'_> {
        MatchedRows(&[])
    }
    fn find(&self, _: ColumnNumber, _: CellWord, _: impl FnMut(RowNumber) -> RowHit) -> RowHit {
        RowHit::Miss
    }
}

struct NullWriter;

impl TableFill for NullWriter {
    fn take(&mut self) -> Vec<CellWord> {
        Vec::new()
    }
    fn column(&mut self, _: Vec<CellWord>) {}
}

impl TableWrite for NullWriter {
    type Table = NullHandle;
    fn row(&mut self, _: &[CellWord]) {}
    fn column(&mut self, _: Vec<CellWord>) {}
    fn gather(&mut self, _: &impl TableColumns, _: &[RowNumber], _: &[ColumnNumber]) {}
    fn append(&mut self, _: &impl TableColumns) {}
    fn finish(self) -> Self::Table {
        NullHandle
    }
}

struct NullAnswers;

impl AnswerWrite for NullAnswers {
    type Table = NullReader;
    fn answer(&mut self, _: Box<[CellWord]>, _: AnswerLocation) {}
    fn finish(self) -> Self::Table {
        NullReader
    }
}

struct NullStore;

impl PackTables for NullStore {
    type Table = NullHandle;
    type Packed = NullReader;
    fn columns<'t>(&self, _: &'t Self::Table) -> impl TableColumns + Copy + 't + use<'t>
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

impl Tables for NullStore {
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
        = core::iter::Empty<NullReader>
    where
        Self: 't;
    type Validated = NullHandle;
    type DistinctKeys = core::iter::Empty<CellWord>;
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
    fn write_prefix(&mut self, _: &Self::Prepared, _: &impl StoredRead) -> Self::Writer {
        NullWriter
    }
    fn write_retained(&mut self, _: &Self::Prepared, _: RowCount) -> Self::Writer {
        NullWriter
    }
    fn write_filled(&mut self, _: &Self::Prepared) -> Self::Filler {
        NullWriter
    }
    fn filled(&mut self, _: Self::Filler) -> Result<Self::Validated, TableError> {
        Ok(NullHandle)
    }
    fn raw<'t>(&self, _: &'t Self::Validated) -> impl TableColumns + Copy + 't + use<'t>
    where
        Self: 't,
    {
        NullReader
    }
    fn bind_words(&mut self, _: &Self::Validated, _: impl FnOnce() -> WordMap) {}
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

impl StoreFactory for NullFactory {
    type Store = NullStore;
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
        crate::DirectSlice::Contiguous([w]) if *w == 1.into()
    ));
    assert!(matches!(
        reader.column(0.into()).direct_slice(),
        crate::DirectSlice::Translated
    ));
    assert_eq!(
        reader.find(0.into(), 0.into(), |_| RowHit::Hit),
        RowHit::Miss
    );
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
    TableFill::column(&mut filler, spare);
    let validated = store.filled(filler).expect("filled");
    assert_eq!(usize::from(store.raw(&validated).rows()), 0);
    store.bind_words(&validated, || {
        crate::table::service::word_map(
            WordRenumbering(&[]),
            crate::table::service::reserved_words(0.into()),
        )
    });
    let bound = store.bound(&validated);
    let distinct = store.distinct(bound);
    assert_eq!(store.each_key(&distinct, 0.into()).len(), 0);
    assert_eq!(usize::from(store.columns(&distinct).rows()), 0);
    let mut prefix = store.write_prefix(&prepared, &renumbered);
    prefix.gather(&reader, &[], &[]);
    prefix.append(&reader);
    TableWrite::column(&mut prefix, Vec::new());
    let retained = store.write_retained(&prepared, 0.into()).finish();
    store.release(prefix.finish());
    store.release(retained);
    store.release(distinct);
    store.release(pop);
    store.release(table);
}
