//! Behavioral proofs for [`super::service::SchedulerCrossFileSpread`].

use super::service::SchedulerCrossFileSpread;
use crate::outbound::scheduler::fixtures::fake::{FailingSchedulerFake, SchedulerFake};
use crate::outbound::scheduler::interface::SchedulerPort;
use crate::outbound::scheduler::types::WorkerCount;
use instrumentation::recording::Recorder;
use ryo_engine::{
    CrossFile as _, CrossFileEnv, CrossFileParts, CrossFileRun, CrossFileService, Handovers,
    MissingContribution, UnboundedBudget,
};
use ryo_language::{
    FilePath, FileProject, LanguageConnection, LanguageError, LanguagePort, LinkedNames,
    ManifestReading, ObservedEntries, ObservedEntryState, ProjectAnswer, ProjectEntries,
    ProjectSearchScope, ProjectToRead, RootPath, SymbolTableService, ToolMessage, UnknownReasons,
};
use ryo_operators::{
    CompareService, KernelsService, OperatorCatalogService, RunService, StopsService,
};
use ryo_relations::{CatalogService, DescriptionService, KindVocabularies, RowWriter};
use ryo_table::{
    AnswerLocation, AnswerWrite, CellKind, CellWord, ColumnNumber, ColumnRead, Count,
    FileRenumbering, KeyReach, MatchedRows, PackTables, PackedColumn, PopulationEquality, RowCount,
    RowHit, RowNumber, Shape, StoreFactory, StoredRead, TableColumns, TableError, TableFill,
    TableRead, TableWrite, Tables, WordMap, WordRenumbering, WorkerShare,
};
use ryo_tree::LocateService;
use std::path::Path;

/// Minimal zero-row table used to exercise `SchedulerCrossFileSpread` through `CrossFileService`.
#[derive(Clone, Debug, Default)]
struct MinimalStore;

/// Minimal zero-row packed table.
#[derive(Clone, Debug, Default)]
struct MinimalPacked;

impl StoredRead for MinimalPacked {
    fn width(&self) -> Count {
        Count::from(0_usize)
    }
    fn kind(&self, _column: ColumnNumber) -> CellKind {
        CellKind::Number
    }
    fn rows(&self) -> RowCount {
        RowCount::from(0_usize)
    }
    fn cell(&self, _row: RowNumber, _column: ColumnNumber) -> CellWord {
        CellWord::from(u64::MAX)
    }
}

/// Minimal column cursor.
#[derive(Clone, Copy, Debug)]
struct MinimalCursor;

impl ColumnRead for MinimalCursor {
    fn at(&self, _row: RowNumber) -> CellWord {
        CellWord::from(u64::MAX)
    }
}

/// Minimal table reader.
#[derive(Clone, Copy, Debug)]
struct MinimalReader;

impl StoredRead for MinimalReader {
    fn width(&self) -> Count {
        Count::from(0_usize)
    }
    fn kind(&self, _column: ColumnNumber) -> CellKind {
        CellKind::Number
    }
    fn rows(&self) -> RowCount {
        RowCount::from(0_usize)
    }
    fn cell(&self, _row: RowNumber, _column: ColumnNumber) -> CellWord {
        CellWord::from(u64::MAX)
    }
}

impl TableColumns for MinimalReader {
    type Cursor<'c>
        = MinimalCursor
    where
        Self: 'c;
    fn column(&self, _column: ColumnNumber) -> Self::Cursor<'_> {
        MinimalCursor
    }
}

impl TableRead for MinimalReader {
    fn matching(&self, _column: ColumnNumber, _key: CellWord, into: &mut Vec<RowNumber>) {
        into.clear();
    }
    fn rows_of(&self, _column: ColumnNumber, _key: CellWord) -> MatchedRows<'_> {
        MatchedRows(&[])
    }
    fn find(
        &self,
        _column: ColumnNumber,
        _key: CellWord,
        _hit: impl FnMut(RowNumber) -> RowHit,
    ) -> RowHit {
        RowHit::Miss
    }
}

/// Minimal table writer/filler.
#[derive(Default)]
struct MinimalWriter;

impl TableFill for MinimalWriter {
    fn take(&mut self) -> Vec<CellWord> {
        Vec::new()
    }
    fn column(&mut self, _cells: Vec<CellWord>) {}
}

impl TableWrite for MinimalWriter {
    type Table = MinimalPacked;
    fn row(&mut self, _cells: &[CellWord]) {}
    fn column(&mut self, _cells: Vec<CellWord>) {}
    fn gather(
        &mut self,
        _from: &impl TableColumns,
        _rows: &[RowNumber],
        _columns: &[ColumnNumber],
    ) {
    }
    fn append(&mut self, _from: &impl TableColumns) {}
    fn finish(self) -> Self::Table {
        MinimalPacked
    }
}

impl AnswerWrite for MinimalWriter {
    type Table = MinimalPacked;
    fn answer(&mut self, _words: Box<[CellWord]>, _location: AnswerLocation) {}
    fn finish(self) -> Self::Table {
        MinimalPacked
    }
}

impl PackTables for MinimalStore {
    type Table = MinimalPacked;
    type Packed = MinimalPacked;
    fn columns<'t>(&self, _table: &'t Self::Table) -> impl TableColumns + Copy + 't + use<'t>
    where
        Self: 't,
    {
        MinimalReader
    }
    fn pack(
        &mut self,
        _table: &Self::Table,
        _origin: CellWord,
        _columns: impl IntoIterator<Item = PackedColumn, IntoIter: ExactSizeIterator>,
    ) -> Result<Self::Packed, TableError> {
        Ok(MinimalPacked)
    }
}

impl Tables for MinimalStore {
    type Reader<'t>
        = MinimalReader
    where
        Self: 't;
    fn read<'t>(&self, _table: &'t Self::Table) -> Self::Reader<'t>
    where
        Self: 't,
    {
        MinimalReader
    }
    type Prepared = Shape;
    type Writer = MinimalWriter;
    type Filler = MinimalWriter;
    type Answers = MinimalPacked;
    type AnswerWriter = MinimalWriter;
    type Pieces<'t>
        = core::iter::Empty<MinimalReader>
    where
        Self: 't;
    type Validated = MinimalPacked;
    type DistinctKeys = core::iter::Empty<CellWord>;
    fn prepare(&mut self, shape: &Shape) -> Self::Prepared {
        shape.clone()
    }
    fn write(&mut self, _shape: &Self::Prepared, _room: RowCount) -> Self::Writer {
        MinimalWriter
    }
    fn write_prefix(&mut self, _shape: &Self::Prepared, _source: &impl StoredRead) -> Self::Writer {
        MinimalWriter
    }
    fn write_retained(&mut self, _shape: &Self::Prepared, _room: RowCount) -> Self::Writer {
        MinimalWriter
    }
    fn write_filled(&mut self, _shape: &Self::Prepared) -> Self::Filler {
        MinimalWriter
    }
    fn filled(&mut self, _fill: Self::Filler) -> Result<Self::Validated, TableError> {
        Ok(MinimalPacked)
    }
    fn raw<'t>(&self, _slot: &'t Self::Validated) -> impl TableColumns + Copy + 't + use<'t>
    where
        Self: 't,
    {
        MinimalReader
    }
    fn bind_words(&mut self, _slot: &Self::Validated, _make: impl FnOnce() -> WordMap) {}
    fn bound(&self, _slot: &Self::Validated) -> Self::Table {
        MinimalPacked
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
        Ok(MinimalPacked)
    }
    fn write_answers(&mut self, _shape: &Self::Prepared, _room: RowCount) -> Self::AnswerWriter {
        MinimalWriter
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

impl StoreFactory for MinimalStore {
    type Store = Self;
    fn worker(&self, _share: WorkerShare) -> Self::Store {
        Self
    }
}

/// Empty language port for testing `SchedulerCrossFileSpread`.
#[derive(Debug, Default)]
struct EmptyLanguage;

impl LanguagePort for EmptyLanguage {
    fn connections(&self) -> &[LanguageConnection] {
        &[]
    }
    fn kind_vocabularies(&self) -> KindVocabularies {
        KindVocabularies(Vec::new())
    }
    fn linked(&self) -> LinkedNames {
        LinkedNames::default()
    }
    fn project(
        &self,
        _project: &ProjectToRead<'_>,
        _symbols: &mut ryo_language::Symbols,
        _rows: &mut dyn RowWriter,
    ) -> Result<ProjectAnswer, LanguageError> {
        Ok(ProjectAnswer::default())
    }
    fn project_entries(&self, _project: &ProjectToRead<'_>) -> ProjectEntries {
        ProjectEntries::default()
    }
    fn reads_manifest(&self, _path: &FilePath) -> ManifestReading {
        ManifestReading::NotRead
    }
    fn unknown_reasons(&self) -> UnknownReasons {
        UnknownReasons::default()
    }
}

/// Empty missing-contribution adapter for tests.
#[derive(Debug, Default)]
struct EmptyMissing;

impl MissingContribution for EmptyMissing {
    fn missing_contribution(&self, _root: &RootPath, _path: &FilePath) -> ToolMessage {
        ToolMessage::from("missing".to_owned())
    }
}

/// Empty file-project bridge for tests.
#[derive(Debug, Default)]
struct EmptyProject {
    /// Declared search scope.
    scope: ProjectSearchScope,
}

impl FileProject for EmptyProject {
    fn entry(&self, _path: &Path) -> ObservedEntryState {
        ObservedEntryState::Missing
    }
    fn entries(&self, _paths: &[FilePath]) -> ObservedEntries {
        ObservedEntries::default()
    }
    fn search_scope(&self) -> &ProjectSearchScope {
        &self.scope
    }
}

/// Test `CrossFileEnv` wired to `SchedulerCrossFileSpread`.
struct SpreadTestEnv<S>(core::marker::PhantomData<S>);

impl<S> CrossFileEnv for SpreadTestEnv<S>
where
    S: SchedulerPort + 'static,
{
    type Language = EmptyLanguage;
    type Stores = MinimalStore;
    type Host = crate::domain::route::types::RequestHosts;
    type Catalog = CatalogService;
    type Description = DescriptionService;
    type Operators = OperatorCatalogService<Recorder>;
    type Symbols = SymbolTableService;
    type Run = RunService<
        KernelsService<CompareService<Recorder>, Recorder>,
        StopsService<Recorder>,
        Recorder,
    >;
    type Locate = LocateService<Recorder>;
    type Spread = SchedulerCrossFileSpread<S, Recorder>;
    type Budget = UnboundedBudget<Recorder>;
    type Missing = EmptyMissing;
    type Instruments = Recorder;
}

/// Builds a `CrossFileService` over `scheduler` and `recorder`.
fn build_service<S>(scheduler: S, recorder: Recorder) -> CrossFileService<SpreadTestEnv<S>>
where
    S: SchedulerPort + 'static,
{
    let run = RunService::new(
        KernelsService::new(CompareService::new(recorder.clone()), recorder.clone()),
        StopsService::new(recorder.clone()),
        recorder.clone(),
    );
    CrossFileService::new(CrossFileParts {
        language: EmptyLanguage,
        stores: MinimalStore,
        catalog: CatalogService,
        description: DescriptionService,
        operators: OperatorCatalogService::new(recorder.clone()),
        symbols: SymbolTableService,
        run,
        locate: LocateService::new(recorder.clone()),
        spread: SchedulerCrossFileSpread::new(scheduler, recorder.clone()),
        budget: UnboundedBudget::new(recorder.clone()),
        missing: EmptyMissing,
        instruments: recorder,
    })
}

#[test]
fn empty_cross_file_run_completes_cleanly_and_records_points() {
    let recorder = Recorder::default();
    let service = build_service(
        SchedulerFake::with_workers(WorkerCount::from(2_u32)),
        recorder.clone(),
    );
    let mut retained = ryo_engine::ClosedPopulations::new();
    let run = CrossFileRun::<crate::domain::route::types::RequestHosts, EmptyProject> {
        requests: &[],
        bindings: &[],
        registered_work: Count::from(0_usize),
    };
    let answer = service.cross_file(run, Handovers(Vec::new()), &mut retained);
    assert!(answer.is_ok(), "empty cross-file run must succeed");
    assert!(
        recorder.snapshot().is_ok(),
        "cross-file spread must record balanced instrumentation spans"
    );

    let failing_service = build_service(FailingSchedulerFake::unavailable(), Recorder::default());
    let run_two = CrossFileRun::<crate::domain::route::types::RequestHosts, EmptyProject> {
        requests: &[],
        bindings: &[],
        registered_work: Count::from(0_usize),
    };
    let empty_fail = failing_service.cross_file(run_two, Handovers(Vec::new()), &mut retained);
    assert!(
        empty_fail.is_ok(),
        "zero-group cross-file run completes without invoking scheduler"
    );
}
