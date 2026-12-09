//! Behavioral proofs for [`super::use_case::RowsUseCaseImpl`] and all seven [`super::errors::RunError`]
//! variants.

use super::errors::RunError;
use super::interface::RowsUseCase as _;
use super::types::RunRequest;
use super::use_case::{RowsEnv, RowsPorts, RowsUseCaseImpl};
use crate::application::pipeline::errors::PipelineError;
use crate::application::pipeline::types::Port;
use crate::domain::decode::types::{Cell, QueryPlurality, RowLimit, Slot};
use crate::domain::route::types::RequestHosts;
use crate::outbound::corpus::fixtures::fake::CorpusFake;
use crate::outbound::corpus::types::{
    CorpusFile, ExecutablePermission, FileBytes, FileSize, ReadFailure,
};
use crate::outbound::kept_run::fixtures::fake::KeptRunFake;
use crate::outbound::load::interface::LoadPort;
use crate::outbound::load::types::LoadGroups;
use crate::outbound::memory::errors::MemoryError;
use crate::outbound::memory::interface::MemoryPort;
use crate::outbound::memory::types::{MemoryBytes, MemoryFailure};
use crate::outbound::path_globs::fixtures::fake::PathGlobsFake;
use crate::outbound::query_headings::errors::HeadingError;
use crate::outbound::query_headings::interface::QueryHeadingsPort;
use crate::outbound::query_headings::types::{Heading, Message};
use crate::outbound::refusal::fixtures::fake::RefusalFake;
use crate::outbound::scheduler::fixtures::fake::SchedulerFake;
use crate::outbound::scheduler::types::WorkerCount;
use crate::outbound::session_report::fixtures::fake::SessionReportFake;
use instrumentation::recording::Recorder;
use ryo_engine::{
    AnswerWords, ClosedPopulations, CrossFile, CrossFileAnswers, CrossFileError, CrossFileRun,
    CrossFileSink, FileAnswers, Handover, Handovers, JobRules, OpenCounters, ProjectInputs,
    ProjectPopulation, RuleAnswer, RuleOutcome, Scan, ScanCounters, ScanFile, ScanInputs,
    ScanResult, ScanWorkers, WorkerState,
};
use ryo_language::{
    FilePath, FileProject, LanguageConnection, LanguageError, LanguagePort, LinkedNames,
    ManifestReading, ProjectAnswer, ProjectEntries, ProjectToRead, SymbolTableService,
    UnknownReasons,
};
use ryo_operators::{
    CompareService, KernelsService, OperatorCatalogService, PrepareService, RuleOrdinal,
    RunService, StopsService,
};
use ryo_plan::lower::service::{LowerEnv, LowerParts};
use ryo_plan::partition::service::PartitionService;
use ryo_plan::passes::service::PassesService;
use ryo_plan::{LowerService, RuleId, WrittenText};
use ryo_programs::load::service::{LoadEnv, LoadService};
use ryo_programs::{Load as _, LoadRequest, LoadedRules, PackSource, RuleSource};
use ryo_relations::{
    CatalogService, DescriptionService, KindVocabularies, RowWriter, TermsService,
};
use ryo_ryoql::parse::service::ParseService;
use ryo_ryoql::syntax::service::{SyntaxEnv, SyntaxService};
use ryo_ryoql::{
    Attribution, ByteOffset, QuerySpan, QueryView, RefusalMessage, RefusedKind, RefusedQuery,
    RyoQlQuery,
};
use ryo_table::{
    AnswerLocation, AnswerWrite, CellKind, CellWord, ColumnNumber, ColumnRead, Count,
    FileRenumbering, KeyReach, MatchedRows, PackTables, PackedColumn, PopulationEquality, RowCount,
    RowHit, RowNumber, Shape, StoreFactory, StoredRead, TableColumns, TableError, TableFill,
    TableRead, TableWrite, Tables, WordMap, WordRenumbering, WorkerShare,
};
use ryo_tree::LocateService;
use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

/// Compact in-memory `StoredRead` answer table for `rows` tests.
#[derive(Clone, Debug, Default)]
struct RowsFakeAnswers {
    /// Column kinds excluding trailing line/column coordinates.
    kinds: Vec<CellKind>,
    /// Rows of `(payload_cells, line, column)`.
    rows: Vec<(Vec<CellWord>, u32, u32)>,
}

impl StoredRead for RowsFakeAnswers {
    fn width(&self) -> Count {
        Count::from(self.kinds.len().saturating_add(2_usize))
    }
    fn kind(&self, column: ColumnNumber) -> CellKind {
        let idx = usize::try_from(u32::from(column)).unwrap_or(usize::MAX);
        self.kinds.get(idx).copied().unwrap_or(CellKind::Number)
    }
    fn rows(&self) -> RowCount {
        RowCount::from(self.rows.len())
    }
    fn cell(&self, row: RowNumber, column: ColumnNumber) -> CellWord {
        let row_idx = usize::try_from(u32::from(row)).unwrap_or(usize::MAX);
        let col_idx = usize::try_from(u32::from(column)).unwrap_or(usize::MAX);
        let Some((cells, line, col)) = self.rows.get(row_idx) else {
            return CellWord::from(u64::MAX);
        };
        if let Some(&word) = cells.get(col_idx) {
            return word;
        }
        if col_idx == cells.len() {
            CellWord::from(u64::from(*line))
        } else {
            CellWord::from(u64::from(*col))
        }
    }
}

/// Minimal in-memory `Tables` double for `rows` tests.
#[derive(Clone, Debug, Default)]
struct RowsFakeStore;

/// Minimal column cursor.
#[derive(Clone, Copy, Debug)]
struct RowsFakeCursor;

impl ColumnRead for RowsFakeCursor {
    fn at(&self, _row: RowNumber) -> CellWord {
        CellWord::from(u64::MAX)
    }
}

/// Minimal table reader.
#[derive(Clone, Copy, Debug)]
struct RowsFakeReader;

impl StoredRead for RowsFakeReader {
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

impl TableColumns for RowsFakeReader {
    type Cursor<'c>
        = RowsFakeCursor
    where
        Self: 'c;
    fn column(&self, _column: ColumnNumber) -> Self::Cursor<'_> {
        RowsFakeCursor
    }
}

impl TableRead for RowsFakeReader {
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

/// Minimal writer/filler.
#[derive(Default)]
struct RowsFakeWriter;

impl TableFill for RowsFakeWriter {
    fn take(&mut self) -> Vec<CellWord> {
        Vec::new()
    }
    fn column(&mut self, _cells: Vec<CellWord>) {}
}

impl TableWrite for RowsFakeWriter {
    type Table = RowsFakeAnswers;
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
        RowsFakeAnswers::default()
    }
}

impl AnswerWrite for RowsFakeWriter {
    type Table = RowsFakeAnswers;
    fn answer(&mut self, _words: Box<[CellWord]>, _location: AnswerLocation) {}
    fn finish(self) -> Self::Table {
        RowsFakeAnswers::default()
    }
}

impl PackTables for RowsFakeStore {
    type Table = RowsFakeAnswers;
    type Packed = RowsFakeAnswers;
    fn columns<'t>(&self, _table: &'t Self::Table) -> impl TableColumns + Copy + 't + use<'t>
    where
        Self: 't,
    {
        RowsFakeReader
    }
    fn pack(
        &mut self,
        _table: &Self::Table,
        _origin: CellWord,
        _columns: impl IntoIterator<Item = PackedColumn, IntoIter: ExactSizeIterator>,
    ) -> Result<Self::Packed, TableError> {
        Ok(RowsFakeAnswers::default())
    }
}

impl Tables for RowsFakeStore {
    type Reader<'t>
        = RowsFakeReader
    where
        Self: 't;
    fn read<'t>(&self, _table: &'t Self::Table) -> Self::Reader<'t>
    where
        Self: 't,
    {
        RowsFakeReader
    }
    type Prepared = Shape;
    type Writer = RowsFakeWriter;
    type Filler = RowsFakeWriter;
    type Answers = RowsFakeAnswers;
    type AnswerWriter = RowsFakeWriter;
    type Pieces<'t>
        = core::iter::Empty<RowsFakeReader>
    where
        Self: 't;
    type Validated = RowsFakeAnswers;
    type DistinctKeys = core::iter::Empty<CellWord>;
    fn prepare(&mut self, shape: &Shape) -> Self::Prepared {
        shape.clone()
    }
    fn write(&mut self, _shape: &Self::Prepared, _room: RowCount) -> Self::Writer {
        RowsFakeWriter
    }
    fn write_prefix(&mut self, _shape: &Self::Prepared, _source: &impl StoredRead) -> Self::Writer {
        RowsFakeWriter
    }
    fn write_retained(&mut self, _shape: &Self::Prepared, _room: RowCount) -> Self::Writer {
        RowsFakeWriter
    }
    fn write_filled(&mut self, _shape: &Self::Prepared) -> Self::Filler {
        RowsFakeWriter
    }
    fn filled(&mut self, _fill: Self::Filler) -> Result<Self::Validated, TableError> {
        Ok(RowsFakeAnswers::default())
    }
    fn raw<'t>(&self, _slot: &'t Self::Validated) -> impl TableColumns + Copy + 't + use<'t>
    where
        Self: 't,
    {
        RowsFakeReader
    }
    fn bind_words(&mut self, _slot: &Self::Validated, _make: impl FnOnce() -> WordMap) {}
    fn bound(&self, _slot: &Self::Validated) -> Self::Table {
        RowsFakeAnswers::default()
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
        Ok(RowsFakeAnswers::default())
    }
    fn write_answers(&mut self, _shape: &Self::Prepared, _room: RowCount) -> Self::AnswerWriter {
        RowsFakeWriter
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

impl StoreFactory for RowsFakeStore {
    type Store = Self;
    fn worker(&self, _share: WorkerShare) -> Self::Store {
        Self
    }
}

/// Worker scratch handle for `RowsFakeScan`.
#[derive(Debug)]
struct RowsScratch;

impl WorkerState for RowsScratch {
    fn open_counters(&self) -> OpenCounters {
        OpenCounters::default()
    }
    fn close(self) {}
}

/// Fake `Scan` emitting `rows_per_file` numeric rows per enabled rule on each scanned file.
#[derive(Clone, Debug)]
struct RowsFakeScan {
    /// Number of rows emitted per rule per file.
    rows_per_file: usize,
}

impl ScanWorkers for RowsFakeScan {
    type Locate = LocateService<Recorder>;
    type Store = RowsFakeStore;
    type Host = RequestHosts;
    type Project = ProjectPopulation<RowsFakeAnswers, Recorder, SymbolTableService>;
    type Shared<'p>
        = ()
    where
        Self::Host: 'p;
    type Scratch<'s>
        = RowsScratch
    where
        Self: 's;
    fn share<'p>(&self, _inputs: ScanInputs<'p, Self::Host>) -> Self::Shared<'p>
    where
        Self::Host: 'p,
    {
    }
    fn open<'s, 'p>(
        &'s self,
        _shared: &'s Self::Shared<'p>,
        _share: WorkerShare,
        _rules: JobRules<'s>,
    ) -> Self::Scratch<'s>
    where
        Self::Host: 'p,
    {
        RowsScratch
    }
}

impl Scan for RowsFakeScan {
    fn scan<'s, X, O>(
        &'s self,
        file: ScanFile<'_, Self::Project, O>,
        _scratch: &mut Self::Scratch<'s>,
        findings: &mut FileAnswers<Self::Store>,
        _cross_file: &mut X,
    ) -> ScanResult
    where
        X: CrossFileSink<Self::Store>,
        O: FileProject,
    {
        for enabled in file.rules.rules {
            let mut rows = Vec::with_capacity(self.rows_per_file);
            for idx in 0_usize..self.rows_per_file {
                let val = u64::try_from(idx.saturating_add(1_usize)).unwrap_or(u64::MAX);
                let line = u32::try_from(idx.saturating_add(1_usize)).unwrap_or(u32::MAX);
                rows.push((vec![CellWord::from(val)], line, 1_u32));
            }
            findings.rules.push(RuleOutcome {
                binding: enabled.binding,
                answer: RuleAnswer::Rows {
                    rows: RowsFakeAnswers {
                        kinds: vec![CellKind::Number],
                        rows,
                    },
                    words: AnswerWords::new(),
                    partial: Vec::new(),
                },
            });
        }
        ScanResult {
            counters: ScanCounters::default(),
            status: Ok(()),
        }
    }

    fn visit_file<O, R>(
        &self,
        _file: ryo_engine::WorkerFile<
            '_,
            '_,
            Self::Store,
            Self::Locate,
            Self::Host,
            Self::Project,
            O,
        >,
        _reader: &mut R,
    ) -> ScanResult
    where
        O: FileProject,
        R: ryo_language::TypedReader,
    {
        ScanResult {
            counters: ScanCounters::default(),
            status: Ok(()),
        }
    }
}

/// Minimal fake `CrossFile` for `rows` tests.
#[derive(Clone, Debug, Default)]
struct RowsFakeCrossFile;

/// Minimal missing-contribution adapter.
#[derive(Clone, Debug, Default)]
struct RowsDummyMissing;

impl ryo_engine::MissingContribution for RowsDummyMissing {
    fn missing_contribution(
        &self,
        _root: &ryo_language::RootPath,
        _path: &FilePath,
    ) -> ryo_language::ToolMessage {
        ryo_language::ToolMessage::from("missing".to_owned())
    }
}

impl CrossFile for RowsFakeCrossFile {
    type Store = RowsFakeStore;
    type Host = RequestHosts;
    type Instruments = Recorder;
    type Symbols = SymbolTableService;

    fn project_population<O>(
        &self,
        _programs: &ryo_programs::Programs,
        _selected: &[RuleOrdinal],
        inputs: ProjectInputs<'_, O>,
    ) -> ProjectPopulation<RowsFakeAnswers, Recorder, SymbolTableService>
    where
        O: FileProject,
    {
        struct RowsFakeCrossFileEnv;
        impl ryo_engine::CrossFileEnv for RowsFakeCrossFileEnv {
            type Language = RowsFakeLanguage;
            type Stores = RowsFakeStore;
            type Host = RequestHosts;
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
            type Spread = ryo_engine::SerialSpread<Recorder>;
            type Budget = ryo_engine::UnboundedBudget<Recorder>;
            type Missing = RowsDummyMissing;
            type Instruments = Recorder;
        }
        let rec = Recorder::default();
        let service =
            ryo_engine::CrossFileService::new(ryo_engine::CrossFileParts::<RowsFakeCrossFileEnv> {
                language: RowsFakeLanguage,
                stores: RowsFakeStore,
                catalog: CatalogService,
                description: DescriptionService,
                operators: OperatorCatalogService::new(rec.clone()),
                symbols: SymbolTableService,
                run: RunService::new(
                    KernelsService::new(CompareService::new(rec.clone()), rec.clone()),
                    StopsService::new(rec.clone()),
                    rec.clone(),
                ),
                locate: LocateService::new(rec.clone()),
                spread: ryo_engine::SerialSpread::new(rec.clone()),
                budget: ryo_engine::UnboundedBudget::new(rec.clone()),
                missing: RowsDummyMissing,
                instruments: rec,
            });
        let empty = ryo_programs::programs(
            ryo_symbols::FrozenDictionary::default(),
            ryo_symbols::TextId::from(0_u32),
            Vec::new(),
            Vec::new(),
        );
        service.project_population(&empty, &[], inputs)
    }

    fn receive(&self, _handover: &mut Handover<Self::Store>) {}

    fn cross_file<O>(
        &self,
        _run: CrossFileRun<'_, Self::Host, O>,
        _handed: Handovers<Self::Store>,
        _retained: &mut ClosedPopulations<RowsFakeAnswers>,
    ) -> Result<CrossFileAnswers<Self::Store>, CrossFileError>
    where
        O: FileProject,
    {
        Ok(CrossFileAnswers {
            rules: Vec::new(),
            unread: Box::new([]),
            dependencies: Vec::new(),
        })
    }
}

/// Empty language port for `rows` tests.
#[derive(Clone, Debug, Default)]
struct RowsFakeLanguage;

impl LanguagePort for RowsFakeLanguage {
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

/// Environment wiring the real kernel `LoadService`.
struct RowsLoadEnv;

impl SyntaxEnv for RowsLoadEnv {
    type Instruments = Recorder;
}

impl LowerEnv for RowsLoadEnv {
    type Compare = CompareService<Recorder>;
    type Catalog = CatalogService;
    type Description = DescriptionService;
    type Terms = TermsService;
    type Operators = OperatorCatalogService<Recorder>;
    type Passes = PassesService<Recorder>;
    type Partition = PartitionService<Recorder>;
    type Instruments = Recorder;
}

impl LoadEnv for RowsLoadEnv {
    type Parse = ParseService<SyntaxService<Self>, Recorder>;
    type Lower = LowerService<Self>;
    type Prepare = PrepareService<KernelsService<CompareService<Recorder>, Recorder>, Recorder>;
    type Terms = TermsService;
    type Instruments = Recorder;
}

/// Real kernel-backed `LoadPort` for `rows` tests.
#[derive(Clone, Debug, Default)]
struct RowsKernelLoad;

impl LoadPort for RowsKernelLoad {
    fn load(&self, groups: LoadGroups<'_>) -> Vec<LoadedRules> {
        let rec = Recorder::default();
        let syntax = SyntaxService::<RowsLoadEnv>::new(rec.clone());
        let parse = ParseService::new(syntax, rec.clone());
        let lower = LowerService::<RowsLoadEnv>::new(LowerParts {
            compare: CompareService::new(rec.clone()),
            catalog: CatalogService,
            description: DescriptionService,
            terms: TermsService,
            operators: OperatorCatalogService::new(rec.clone()),
            passes: PassesService::new(rec.clone()),
            partition: PartitionService::new(rec.clone()),
            instruments: rec.clone(),
        });
        let prepare = PrepareService::new(
            KernelsService::new(CompareService::new(rec.clone()), rec.clone()),
            rec.clone(),
        );
        let loader = LoadService::<RowsLoadEnv>::new(parse, lower, prepare, TermsService, rec);

        let mut results = Vec::with_capacity(groups.groups.len());
        for group in groups.groups {
            let per_pack: Vec<Vec<RuleSource<'_>>> = group
                .packs
                .iter()
                .map(|pack| {
                    pack.rules
                        .iter()
                        .map(|rule| RuleSource {
                            rule: rule.rule,
                            role: rule.role,
                            text: rule.text,
                            parameters: rule.parameters,
                            observes: rule.observes,
                            ordinal: rule.ordinal,
                            tables: rule.tables,
                        })
                        .collect()
                })
                .collect();
            let packs: Vec<PackSource<'_>> = group
                .packs
                .iter()
                .zip(per_pack.iter())
                .map(|(pack, rules)| PackSource {
                    modules: pack.modules,
                    rules: rules.as_slice(),
                })
                .collect();
            results.push(loader.load(LoadRequest {
                packs: packs.as_slice(),
                hosted: group.hosted,
                languages: group.languages,
            }));
        }
        results
    }
}

/// Sequence-scripted `MemoryPort` supporting distinct before/after readings and call counting.
#[derive(Clone, Debug)]
struct SequenceMemory {
    /// Budget answer.
    budget: Result<MemoryBytes, MemoryError>,
    /// Queue of resident-bytes readings returned in order (last repeats if exhausted).
    readings: Arc<Mutex<VecDeque<Result<MemoryBytes, MemoryError>>>>,
    /// Total `budget()` calls observed.
    budget_calls: Arc<AtomicUsize>,
}

impl SequenceMemory {
    /// Builds a memory probe answering `budget` and scripted `readings`.
    fn new(
        budget: Result<MemoryBytes, MemoryError>,
        readings: Vec<Result<MemoryBytes, MemoryError>>,
    ) -> Self {
        Self {
            budget,
            readings: Arc::new(Mutex::new(readings.into())),
            budget_calls: Arc::new(AtomicUsize::new(0_usize)),
        }
    }
}

impl MemoryPort for SequenceMemory {
    fn budget(&self) -> Result<MemoryBytes, MemoryError> {
        let _prev = self.budget_calls.fetch_add(1_usize, Ordering::SeqCst);
        self.budget.clone()
    }

    fn resident_bytes(&self) -> Result<MemoryBytes, MemoryError> {
        let mut queue = self.readings.lock().unwrap_or_else(PoisonError::into_inner);
        if queue.len() > 1_usize {
            queue
                .pop_front()
                .unwrap_or_else(|| Ok(MemoryBytes::from(0_u64)))
        } else {
            queue
                .front()
                .cloned()
                .unwrap_or_else(|| Ok(MemoryBytes::from(0_u64)))
        }
    }
}

/// Shared synchronized queue of scripted heading answers.
type HeadingQueue = Arc<Mutex<VecDeque<Result<Vec<Heading>, HeadingError>>>>;

/// Scripted `QueryHeadingsPort` answering a queue of per-query results.
#[derive(Clone, Debug)]
struct SequenceHeadings {
    /// Per-query answers popped in order.
    answers: HeadingQueue,
}

impl SequenceHeadings {
    /// Builds a headings double with one answer per query in order.
    fn new(answers: Vec<Result<Vec<Heading>, HeadingError>>) -> Self {
        Self {
            answers: Arc::new(Mutex::new(answers.into())),
        }
    }
}

impl QueryHeadingsPort for SequenceHeadings {
    fn headings(&self, _query: &RyoQlQuery) -> Result<Vec<Heading>, HeadingError> {
        self.answers
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .pop_front()
            .unwrap_or_else(|| Ok(Vec::new()))
    }
}

/// Static test environment for [`RowsUseCaseImpl`].
struct TestRowsEnv;

impl RowsEnv for TestRowsEnv {
    type CrossFile = RowsFakeCrossFile;
    type Scan = RowsFakeScan;
    type Language = RowsFakeLanguage;
    type Load = RowsKernelLoad;
    type Corpus = CorpusFake;
    type PathGlobs = PathGlobsFake;
    type KeptRun = KeptRunFake;
    type SessionReport = SessionReportFake;
    type Refusal = RefusalFake;
    type Scheduler = SchedulerFake;
    type Memory = SequenceMemory;
    type Headings = SequenceHeadings;
    type Instruments = Recorder;
}

/// Parses a valid minimal query projecting `lines`.
fn sample_query() -> RyoQlQuery {
    RyoQlQuery::try_from(QueryView::from(
        "let rows = select lines from \"filesystem.line-count\";\nemit rows subject lines key(lines);",
    ))
    .expect("sample query must parse")
}

/// Builds a `RowsUseCaseImpl` over the supplied test doubles.
fn build_rows(
    rows_per_file: usize,
    files: Vec<&str>,
    memory: SequenceMemory,
    headings: SequenceHeadings,
) -> RowsUseCaseImpl<TestRowsEnv> {
    let corpus_files: Vec<CorpusFile> = files
        .into_iter()
        .map(|name| CorpusFile {
            executable: ExecutablePermission::PosixNotExecutable,
            path: FilePath::from(name.to_owned()),
            bytes: FileBytes::from(b"content".as_slice()),
        })
        .collect();
    RowsUseCaseImpl::<TestRowsEnv>::new(
        RowsPorts {
            scan: RowsFakeScan { rows_per_file },
            cross_file: RowsFakeCrossFile,
            language: RowsFakeLanguage,
            load: RowsKernelLoad,
            corpus: CorpusFake::from_files(corpus_files),
            path_globs: PathGlobsFake,
            kept_run: KeptRunFake::new(),
            session_report: SessionReportFake::default(),
            refusal: RefusalFake::unspanned(),
            scheduler: SchedulerFake::with_workers(WorkerCount::from(1_u32)),
            memory,
            headings,
        },
        Recorder::default(),
    )
}

#[test]
fn rows_projects_unioned_headings_truncates_at_limit_and_fills_missing_cells() {
    let memory = SequenceMemory::new(
        Ok(MemoryBytes::from(1000_u64)),
        vec![
            Ok(MemoryBytes::from(100_u64)),
            Ok(MemoryBytes::from(200_u64)),
        ],
    );
    let headings = SequenceHeadings::new(vec![
        Ok(vec![Heading::from("lines")]),
        Ok(vec![Heading::from("lines"), Heading::from("extra")]),
    ]);
    let uc = build_rows(2_usize, vec!["a.txt"], memory, headings);
    let report = uc
        .rows(RunRequest {
            root: PathBuf::from("/repo"),
            queries: vec![sample_query(), sample_query()],
            limit: RowLimit::from(2_usize),
        })
        .expect("rows must succeed");

    assert_eq!(
        report.columns,
        vec![
            Heading::from("rule"),
            Heading::from("lines"),
            Heading::from("extra"),
            Heading::from("line"),
            Heading::from("column"),
        ],
        "several queries prefix rule, union headings once in order, and append line/column"
    );
    assert_eq!(
        report.total,
        RowCount::from(4_usize),
        "total counts all 4 rows"
    );
    assert_eq!(
        report.shown,
        RowCount::from(2_usize),
        "shown respects RowLimit(2)"
    );
    assert_eq!(
        report.rows.first().and_then(|row| row.cells.get(2_usize)),
        Some(&Slot::Nothing),
        "missing extra column fills with Slot::Nothing"
    );
    assert_eq!(
        report.rows.first().and_then(|row| row.cells.get(1_usize)),
        Some(&Slot::Value(Cell::Number(1_i64))),
        "present numeric cell is preserved"
    );
}

#[test]
fn rows_preserves_headings_for_zero_rows() {
    let memory = SequenceMemory::new(
        Ok(MemoryBytes::from(1000_u64)),
        vec![Ok(MemoryBytes::from(100_u64))],
    );
    let headings = SequenceHeadings::new(vec![Ok(vec![Heading::from("line_count")])]);
    let uc = build_rows(0_usize, Vec::new(), memory, headings);
    let report = uc
        .rows(RunRequest {
            root: PathBuf::from("/repo"),
            queries: vec![sample_query()],
            limit: RowLimit::default(),
        })
        .expect("zero-row run must succeed");

    assert_eq!(
        report.columns,
        vec![
            Heading::from("line_count"),
            Heading::from("line"),
            Heading::from("column"),
        ],
        "zero-row single query retains checked headings"
    );
    assert_eq!(report.total, RowCount::from(0_usize), "zero total rows");
    assert_eq!(report.shown, RowCount::from(0_usize), "zero shown rows");
}

#[test]
fn refused_second_query_is_numbered_from_one_before_memory_probe() {
    let memory = SequenceMemory::new(
        Ok(MemoryBytes::from(1000_u64)),
        vec![Ok(MemoryBytes::from(100_u64))],
    );
    let budget_calls = Arc::clone(&memory.budget_calls);
    let headings = SequenceHeadings::new(vec![
        Ok(vec![Heading::from("line_count")]),
        Err(HeadingError::Refused {
            reason: Message::from("bad column"),
        }),
    ]);
    let uc = build_rows(1_usize, vec!["a.txt"], memory, headings);
    let result = uc.rows(RunRequest {
        root: PathBuf::from("/repo"),
        queries: vec![sample_query(), sample_query()],
        limit: RowLimit::default(),
    });
    assert_eq!(
        result,
        Err(RunError::Query {
            reason: Message::from("rule `2`: bad column"),
        }),
        "second refused query must be numbered from 1"
    );
    assert_eq!(
        budget_calls.load(Ordering::SeqCst),
        0_usize,
        "memory port must not be read when headings refuse a query"
    );
}

#[test]
fn budget_exceeded_before_and_after_run_returns_memory_budget_exceeded() {
    let over_before = SequenceMemory::new(
        Ok(MemoryBytes::from(500_u64)),
        vec![Ok(MemoryBytes::from(900_u64))],
    );
    let headings_before = SequenceHeadings::new(vec![Ok(vec![Heading::from("line_count")])]);
    let uc_before = build_rows(1_usize, vec!["a.txt"], over_before, headings_before);
    let err_before = uc_before.rows(RunRequest {
        root: PathBuf::from("/repo"),
        queries: vec![sample_query()],
        limit: RowLimit::default(),
    });
    assert!(
        matches!(
            err_before,
            Err(RunError::MemoryBudgetExceeded {
                used: MemoryBytes(900_u64),
                budget: MemoryBytes(500_u64),
                ..
            })
        ),
        "exceeding budget before run must fail with MemoryBudgetExceeded"
    );

    let over_after = SequenceMemory::new(
        Ok(MemoryBytes::from(500_u64)),
        vec![
            Ok(MemoryBytes::from(200_u64)),
            Ok(MemoryBytes::from(750_u64)),
        ],
    );
    let headings_after = SequenceHeadings::new(vec![Ok(vec![Heading::from("line_count")])]);
    let uc_after = build_rows(1_usize, vec!["a.txt"], over_after, headings_after);
    let err_after = uc_after.rows(RunRequest {
        root: PathBuf::from("/repo"),
        queries: vec![sample_query()],
        limit: RowLimit::default(),
    });
    assert!(
        matches!(
            err_after,
            Err(RunError::MemoryBudgetExceeded {
                used: MemoryBytes(750_u64),
                budget: MemoryBytes(500_u64),
                ..
            })
        ),
        "exceeding budget after run must fail with MemoryBudgetExceeded"
    );
}

#[test]
fn memory_probe_failure_maps_to_io_memory() {
    let failing_mem = SequenceMemory::new(
        Err(MemoryError::Unreadable {
            reason: MemoryFailure::from("mem fail".to_owned()),
        }),
        Vec::new(),
    );
    let headings = SequenceHeadings::new(vec![Ok(vec![Heading::from("line_count")])]);
    let uc = build_rows(1_usize, vec!["a.txt"], failing_mem, headings);
    let mem_err = uc.rows(RunRequest {
        root: PathBuf::from("/repo"),
        queries: vec![sample_query()],
        limit: RowLimit::default(),
    });
    assert!(
        matches!(
            mem_err,
            Err(RunError::Io {
                what: Port::Memory,
                ..
            })
        ),
        "memory failure must map to RunError::Io(Port::Memory)"
    );
}

#[test]
fn pipeline_errors_map_to_all_seven_run_error_variants() {
    let id = RuleId::try_from(WrittenText::from("1".to_owned())).expect("rule id must be valid");
    let refused = RefusedQuery {
        kind: RefusedKind::Syntax,
        message: RefusalMessage::from("bad syntax".to_owned()),
        span: QuerySpan {
            start: ByteOffset::from(0_usize),
            end: ByteOffset::from(3_usize),
        },
        origin: Attribution::Unlocated,
    };

    assert_eq!(
        RunError::from_pipeline(
            PipelineError::Rule {
                id: id.clone(),
                error: refused,
            },
            QueryPlurality::One
        ),
        RunError::Query {
            reason: Message::from("bad syntax"),
        },
        "single-query rule refusal omits rule prefix"
    );
    assert_eq!(
        RunError::from_pipeline(
            PipelineError::MissingParameter { id: id.clone() },
            QueryPlurality::Several
        ),
        RunError::Query {
            reason: Message::from("rule `1`: missing parameter"),
        },
        "multi-query missing parameter includes rule prefix"
    );
    assert_eq!(
        RunError::from_pipeline(
            PipelineError::Execution {
                reason: Message::from("boom"),
            },
            QueryPlurality::One
        ),
        RunError::Evaluate {
            reason: Message::from("boom"),
        },
        "execution maps to Evaluate"
    );
    assert_eq!(
        RunError::from_pipeline(
            PipelineError::Io {
                what: Port::Corpus,
                reason: ReadFailure::from("denied".to_owned()),
            },
            QueryPlurality::One
        ),
        RunError::Io {
            what: Port::Corpus,
            reason: ReadFailure::from("denied".to_owned()),
        },
        "Io stays Io"
    );
}

#[test]
fn pipeline_budget_size_path_and_language_errors_map_cleanly() {
    let id = RuleId::try_from(WrittenText::from("1".to_owned())).expect("rule id must be valid");
    assert_eq!(
        RunError::from_pipeline(
            PipelineError::PathNotText {
                path: PathBuf::from("/bad"),
            },
            QueryPlurality::One
        ),
        RunError::PathNotText {
            path: PathBuf::from("/bad"),
        },
        "PathNotText stays PathNotText"
    );
    assert_eq!(
        RunError::from_pipeline(
            PipelineError::TooLarge {
                size: FileSize::from(10_u64),
                budget: FileSize::from(5_u64),
            },
            QueryPlurality::One
        ),
        RunError::TooLarge {
            size: FileSize::from(10_u64),
            budget: FileSize::from(5_u64),
        },
        "TooLarge stays TooLarge"
    );
    assert_eq!(
        RunError::from_pipeline(
            PipelineError::MemoryBudgetExceeded {
                used: MemoryBytes::from(9_u64),
                budget: MemoryBytes::from(4_u64),
                plans: vec![id.clone()],
            },
            QueryPlurality::One
        ),
        RunError::MemoryBudgetExceeded {
            used: MemoryBytes::from(9_u64),
            budget: MemoryBytes::from(4_u64),
            plans: vec![id],
        },
        "MemoryBudgetExceeded stays MemoryBudgetExceeded"
    );
    assert!(
        matches!(
            RunError::from_pipeline(
                PipelineError::SourceLanguage {
                    name: ryo_relations::LanguageName::from("missing".to_owned()),
                },
                QueryPlurality::One
            ),
            RunError::Language { .. }
        ),
        "other admission errors map to Language"
    );
}
