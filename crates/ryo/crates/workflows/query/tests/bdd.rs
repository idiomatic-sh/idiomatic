//! Acceptance runner for `ryo_query` (`query` and `rows`) Cucumber features.

#![expect(
    clippy::shadow_unrelated,
    reason = "bdd-runner template fixes the exact function tokens"
)]

use instrumentation::recording::Recorder;
use ryo_engine::{
    AnswerWords, ClosedPopulations, CrossFile, CrossFileAnswers, CrossFileError, CrossFileRun,
    CrossFileSink, FileAnswers, Handover, Handovers, JobRules, OpenCounters, ProjectInputs,
    ProjectPopulation, RuleAnswer, RuleOutcome, Scan, ScanCounters, ScanFile, ScanInputs,
    ScanResult, ScanWorkers, WorkerState,
};
use ryo_language::{
    FilePath, FileProject, GivenProjectInventory, LanguageConnection, LanguageError, LanguagePort,
    LinkedNames, ManifestReading, ObservedEntryState, ProjectAnswer, ProjectEntries,
    ProjectSearchScope, ProjectToRead, SymbolTableService, UnknownReasons,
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
use ryo_query::inbound::use_cases::query::interface::QueryUseCase as _;
use ryo_query::inbound::use_cases::query::use_case::{QueryEnv, QueryPorts, QueryUseCaseImpl};
use ryo_query::inbound::use_cases::rows::interface::RowsUseCase as _;
use ryo_query::inbound::use_cases::rows::use_case::{RowsEnv, RowsPorts, RowsUseCaseImpl};
use ryo_query::outbound::cache::types::{KeptKey, KeptScope};
use ryo_query::outbound::corpus::types::{
    CorpusEntry, CorpusInput, CorpusInventory, FileOrigin, FileSize, FileStat, FileVersion,
    OriginatingRoot, OwnedCorpusEntry, RootState, Stamp, StampedEntry,
};
use ryo_query::outbound::load::types::LoadGroups;
use ryo_query::{
    CacheError, CaseSource, ClosedInventory, Corpus, CorpusError, CorpusFile, CorpusListing,
    CorpusPort, ExecutablePermission, Glob, Heading, HeadingError, JobNumber, KeptCall, KeptLookup,
    KeptRunPort, ListedNumber, LoadPort, MemoryBytes, MemoryError, MemoryPort, NamedQuery,
    PathGlobsError, PathGlobsPort, ProjectAuthorityInputs, QueryApplicability, QueryError,
    QueryHeadingsPort, QueryReport, QueryRequest, ReadFailure, Refusal, RefusalPort,
    RepositorySource, RequestHosts, RoundTally, RowLimit, RunError, RunReport, RunRequest,
    SchedulerError, SchedulerPort, ScopeChange, SessionReportPort, SourceLanguage, SourceText,
    Spread, WorkerCount,
};
use ryo_relations::{
    CatalogService, DescriptionService, HostedRelation, KindVocabularies, RowWriter, TermsService,
};
use ryo_ryoql::parse::service::ParseService;
use ryo_ryoql::syntax::service::{SyntaxEnv, SyntaxService};
use ryo_ryoql::{QueryView, RyoQlQuery};
use ryo_table::{
    AnswerLocation, AnswerWrite, CellKind, CellWord, ColumnNumber, ColumnRead, Count,
    FileRenumbering, KeyReach, MatchedRows, PackTables, PackedColumn, PopulationEquality, RowCount,
    RowHit, RowNumber, Shape, StoreFactory, StoredRead, TableColumns, TableError, TableFill,
    TableRead, TableWrite, Tables, WordMap, WordRenumbering, WorkerShare,
};
use ryo_tree::LocateService;
use std::collections::{BTreeMap, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

#[path = "../src/inbound/use_cases/query/acceptance.rs"]
mod query;

#[path = "../src/inbound/use_cases/rows/acceptance.rs"]
mod rows;

/// Scripted per-file scan mode for BDD scenarios.
#[derive(Clone, Copy, Debug, Default)]
enum BddScanMode {
    /// Emit one numeric row per scanned file carrying its byte length (or `rows_per_file` rows).
    #[default]
    EmitRows,
    /// Report `RuleAnswer::SyntaxRejected` for every scanned file.
    SyntaxRejected,
}

/// Cucumber world shared across `query` and `rows` acceptance steps.
#[derive(Debug, cucumber::World)]
struct Behavior {
    /// Input requests for `query` scenarios.
    query_requests: Vec<QueryRequest>,
    /// Observed results from the last `query` run.
    query_results: Vec<Result<QueryReport, QueryError>>,
    /// Shared in-memory kept scopes surviving across reruns in a scenario.
    kept_scopes: Arc<Mutex<BTreeMap<KeptKey, KeptScope>>>,
    /// Optional cache lookup error injected for failure scenarios.
    lookup_error: Option<CacheError>,
    /// Optional spanned refusal returned by `RefusalPort`.
    spanned_refusal: Option<Refusal>,
    /// Scan mode active for `query` scenarios.
    scan_mode: BddScanMode,
    /// Load calls recorded on the most recent `query` run.
    last_load_calls: usize,
    /// Scan calls recorded on the most recent `query` run.
    last_scan_calls: usize,
    /// File paths provisioned in the `rows` corpus.
    rows_files: Vec<String>,
    /// Rows emitted per file in `rows` scenarios.
    rows_per_file: usize,
    /// Budget answer for `rows` scenarios.
    rows_budget: Result<MemoryBytes, MemoryError>,
    /// Resident-bytes answer for `rows` scenarios.
    rows_resident: Result<MemoryBytes, MemoryError>,
    /// Queries passed to `rows`.
    rows_queries: Vec<RyoQlQuery>,
    /// Headings answers scripted per query in `rows`.
    rows_headings: Vec<Result<Vec<Heading>, HeadingError>>,
    /// Display row limit for `rows`.
    rows_limit: RowLimit,
    /// Captured `rows` verdict.
    rows_result: Option<Result<RunReport, RunError>>,
    /// Observed `MemoryPort::budget` calls during `rows`.
    rows_memory_budget_calls: usize,
}

impl Default for Behavior {
    fn default() -> Self {
        Self {
            query_requests: Vec::new(),
            query_results: Vec::new(),
            kept_scopes: Arc::new(Mutex::new(BTreeMap::new())),
            lookup_error: None,
            spanned_refusal: None,
            scan_mode: BddScanMode::EmitRows,
            last_load_calls: 0_usize,
            last_scan_calls: 0_usize,
            rows_files: Vec::new(),
            rows_per_file: 1_usize,
            rows_budget: Ok(MemoryBytes::from(1000_u64)),
            rows_resident: Ok(MemoryBytes::from(100_u64)),
            rows_queries: Vec::new(),
            rows_headings: Vec::new(),
            rows_limit: RowLimit::default(),
            rows_result: None,
            rows_memory_budget_calls: 0_usize,
        }
    }
}

/// Compact in-memory `StoredRead` answer table for BDD execution.
#[derive(Clone, Debug, Default)]
struct BddAnswers {
    /// Column kinds excluding trailing coordinates.
    kinds: Vec<CellKind>,
    /// Rows of `(payload_words, line, column)`.
    rows: Vec<(Vec<CellWord>, u32, u32)>,
}

impl StoredRead for BddAnswers {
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

/// Minimal in-memory `Tables` double for BDD scenarios.
#[derive(Clone, Debug, Default)]
struct BddStore;

/// Minimal column cursor.
#[derive(Clone, Copy, Debug)]
struct BddCursor;

impl ColumnRead for BddCursor {
    fn at(&self, _row: RowNumber) -> CellWord {
        CellWord::from(u64::MAX)
    }
}

/// Minimal table reader.
#[derive(Clone, Copy, Debug)]
struct BddReader;

impl StoredRead for BddReader {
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

impl TableColumns for BddReader {
    type Cursor<'c>
        = BddCursor
    where
        Self: 'c;
    fn column(&self, _column: ColumnNumber) -> Self::Cursor<'_> {
        BddCursor
    }
}

impl TableRead for BddReader {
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
struct BddWriter;

impl TableFill for BddWriter {
    fn take(&mut self) -> Vec<CellWord> {
        Vec::new()
    }
    fn column(&mut self, _cells: Vec<CellWord>) {}
}

impl TableWrite for BddWriter {
    type Table = BddAnswers;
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
        BddAnswers::default()
    }
}

impl AnswerWrite for BddWriter {
    type Table = BddAnswers;
    fn answer(&mut self, _words: Box<[CellWord]>, _location: AnswerLocation) {}
    fn finish(self) -> Self::Table {
        BddAnswers::default()
    }
}

impl PackTables for BddStore {
    type Table = BddAnswers;
    type Packed = BddAnswers;
    fn columns<'t>(&self, _table: &'t Self::Table) -> impl TableColumns + Copy + 't + use<'t>
    where
        Self: 't,
    {
        BddReader
    }
    fn pack(
        &mut self,
        _table: &Self::Table,
        _origin: CellWord,
        _columns: impl IntoIterator<Item = PackedColumn, IntoIter: ExactSizeIterator>,
    ) -> Result<Self::Packed, TableError> {
        Ok(BddAnswers::default())
    }
}

impl Tables for BddStore {
    type Reader<'t>
        = BddReader
    where
        Self: 't;
    fn read<'t>(&self, _table: &'t Self::Table) -> Self::Reader<'t>
    where
        Self: 't,
    {
        BddReader
    }
    type Prepared = Shape;
    type Writer = BddWriter;
    type Filler = BddWriter;
    type Answers = BddAnswers;
    type AnswerWriter = BddWriter;
    type Pieces<'t>
        = core::iter::Empty<BddReader>
    where
        Self: 't;
    type Validated = BddAnswers;
    type DistinctKeys = core::iter::Empty<CellWord>;
    fn prepare(&mut self, shape: &Shape) -> Self::Prepared {
        shape.clone()
    }
    fn write(&mut self, _shape: &Self::Prepared, _room: RowCount) -> Self::Writer {
        BddWriter
    }
    fn write_prefix(&mut self, _shape: &Self::Prepared, _source: &impl StoredRead) -> Self::Writer {
        BddWriter
    }
    fn write_retained(&mut self, _shape: &Self::Prepared, _room: RowCount) -> Self::Writer {
        BddWriter
    }
    fn write_filled(&mut self, _shape: &Self::Prepared) -> Self::Filler {
        BddWriter
    }
    fn filled(&mut self, _fill: Self::Filler) -> Result<Self::Validated, TableError> {
        Ok(BddAnswers::default())
    }
    fn raw<'t>(&self, _slot: &'t Self::Validated) -> impl TableColumns + Copy + 't + use<'t>
    where
        Self: 't,
    {
        BddReader
    }
    fn bind_words(&mut self, _slot: &Self::Validated, _make: impl FnOnce() -> WordMap) {}
    fn bound(&self, _slot: &Self::Validated) -> Self::Table {
        BddAnswers::default()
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
        Ok(BddAnswers::default())
    }
    fn write_answers(&mut self, _shape: &Self::Prepared, _room: RowCount) -> Self::AnswerWriter {
        BddWriter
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

impl StoreFactory for BddStore {
    type Store = Self;
    fn worker(&self, _share: WorkerShare) -> Self::Store {
        Self
    }
}

/// Worker scratch for `BddScan`.
#[derive(Debug)]
struct BddScratch;

impl WorkerState for BddScratch {
    fn open_counters(&self) -> OpenCounters {
        OpenCounters::default()
    }
    fn close(self) {}
}

/// Scan test double for BDD scenarios.
#[derive(Clone, Debug)]
struct BddScan {
    /// Scan call counter.
    scans: Arc<AtomicUsize>,
    /// Active scan mode.
    mode: BddScanMode,
    /// Rows emitted per file in `EmitRows` mode.
    rows_per_file: usize,
}

impl ScanWorkers for BddScan {
    type Locate = LocateService<Recorder>;
    type Store = BddStore;
    type Host = RequestHosts;
    type Project = ProjectPopulation<BddAnswers, Recorder, SymbolTableService>;
    type Shared<'p>
        = ()
    where
        Self::Host: 'p;
    type Scratch<'s>
        = BddScratch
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
        BddScratch
    }
}

impl Scan for BddScan {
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
        let _prev = self.scans.fetch_add(1_usize, Ordering::SeqCst);
        let byte_len = match file.read {
            ryo_engine::FileRead::Available { bytes, .. } => {
                let slice: &[u8] = bytes.into();
                u64::try_from(slice.len()).unwrap_or(u64::MAX)
            }
            ryo_engine::FileRead::Missing(_) | ryo_engine::FileRead::Unreadable(_) => 0_u64,
        };
        for enabled in file.rules.rules {
            let answer = match self.mode {
                BddScanMode::EmitRows => {
                    let mut rows = Vec::with_capacity(self.rows_per_file);
                    for idx in 0_usize..self.rows_per_file {
                        let val = byte_len.saturating_add(u64::try_from(idx).unwrap_or(0_u64));
                        let line = u32::try_from(idx.saturating_add(1_usize)).unwrap_or(1_u32);
                        rows.push((vec![CellWord::from(val)], line, 1_u32));
                    }
                    RuleAnswer::Rows {
                        rows: BddAnswers {
                            kinds: vec![CellKind::Number],
                            rows,
                        },
                        words: AnswerWords::new(),
                        partial: Vec::new(),
                    }
                }
                BddScanMode::SyntaxRejected => RuleAnswer::SyntaxRejected,
            };
            findings.rules.push(RuleOutcome {
                binding: enabled.binding,
                answer,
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

/// Minimal missing-contribution adapter for BDD.
#[derive(Clone, Debug, Default)]
struct BddMissing;

impl ryo_engine::MissingContribution for BddMissing {
    fn missing_contribution(
        &self,
        _root: &ryo_language::RootPath,
        _path: &FilePath,
    ) -> ryo_language::ToolMessage {
        ryo_language::ToolMessage::from("missing".to_owned())
    }
}

/// Cross-file test double for BDD scenarios.
#[derive(Clone, Debug, Default)]
struct BddCrossFile;

impl CrossFile for BddCrossFile {
    type Store = BddStore;
    type Host = RequestHosts;
    type Instruments = Recorder;
    type Symbols = SymbolTableService;

    fn project_population<O>(
        &self,
        _programs: &ryo_programs::Programs,
        _selected: &[RuleOrdinal],
        inputs: ProjectInputs<'_, O>,
    ) -> ProjectPopulation<BddAnswers, Recorder, SymbolTableService>
    where
        O: FileProject,
    {
        struct BddCrossFileEnv;
        impl ryo_engine::CrossFileEnv for BddCrossFileEnv {
            type Language = BddLanguage;
            type Stores = BddStore;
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
            type Missing = BddMissing;
            type Instruments = Recorder;
        }
        let rec = Recorder::default();
        let service =
            ryo_engine::CrossFileService::new(ryo_engine::CrossFileParts::<BddCrossFileEnv> {
                language: BddLanguage,
                stores: BddStore,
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
                missing: BddMissing,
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
        _retained: &mut ClosedPopulations<BddAnswers>,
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

/// Empty language port for BDD scenarios.
#[derive(Clone, Debug, Default)]
struct BddLanguage;

impl LanguagePort for BddLanguage {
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

/// Kernel `LoadService` environment for BDD.
struct BddLoadEnv;

impl SyntaxEnv for BddLoadEnv {
    type Instruments = Recorder;
}

impl LowerEnv for BddLoadEnv {
    type Compare = CompareService<Recorder>;
    type Catalog = CatalogService;
    type Description = DescriptionService;
    type Terms = TermsService;
    type Operators = OperatorCatalogService<Recorder>;
    type Passes = PassesService<Recorder>;
    type Partition = PartitionService<Recorder>;
    type Instruments = Recorder;
}

impl LoadEnv for BddLoadEnv {
    type Parse = ParseService<SyntaxService<Self>, Recorder>;
    type Lower = LowerService<Self>;
    type Prepare = PrepareService<KernelsService<CompareService<Recorder>, Recorder>, Recorder>;
    type Terms = TermsService;
    type Instruments = Recorder;
}

/// Kernel-backed `LoadPort` counting every load envelope call.
#[derive(Clone, Debug)]
struct BddLoad {
    /// Envelope call counter.
    calls: Arc<AtomicUsize>,
}

impl LoadPort for BddLoad {
    fn load(&self, groups: LoadGroups<'_>) -> Vec<LoadedRules> {
        let _prev = self.calls.fetch_add(1_usize, Ordering::SeqCst);
        let rec = Recorder::default();
        let syntax = SyntaxService::<BddLoadEnv>::new(rec.clone());
        let parse = ParseService::new(syntax, rec.clone());
        let lower = LowerService::<BddLoadEnv>::new(LowerParts {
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
        let loader = LoadService::<BddLoadEnv>::new(parse, lower, prepare, TermsService, rec);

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

/// In-memory `CorpusPort` for BDD scenarios.
#[derive(Clone, Debug, Default)]
struct BddCorpus {
    /// Stored files keyed by path.
    files: BTreeMap<FilePath, CorpusFile>,
}

impl CorpusPort for BddCorpus {
    fn inventory(&self, listing: CorpusListing) -> Result<CorpusInventory, CorpusError> {
        match listing {
            CorpusListing::Listed(paths) => Ok(CorpusInventory::Listed {
                paths,
                overlay: Vec::new(),
            }),
            CorpusListing::Walked => Ok(CorpusInventory::Walked(
                self.files
                    .values()
                    .map(|file| {
                        CorpusInput::Available(OwnedCorpusEntry::Stamped(StampedEntry {
                            path: file.path.clone(),
                            stamp: Stamp {
                                origin: FileOrigin::Given,
                                size: FileSize::from(
                                    u64::try_from(file.bytes.as_ref().len()).unwrap_or(u64::MAX),
                                ),
                                executable: file.executable,
                            },
                        }))
                    })
                    .collect(),
            )),
        }
    }

    fn read(&self, entry: CorpusEntry<'_>) -> Result<FileVersion, CorpusError> {
        let path = match entry {
            CorpusEntry::Listed(path) => path,
            CorpusEntry::Stamped(stamped) => &stamped.path,
        };
        let Some(file) = self.files.get(path) else {
            return Err(CorpusError::Missing {
                path: path.clone(),
                reason: ReadFailure::from("not found".to_owned()),
            });
        };
        Ok(FileVersion {
            bytes: file.bytes.clone(),
            stamp: Stamp {
                origin: FileOrigin::Given,
                size: FileSize::from(u64::try_from(file.bytes.as_ref().len()).unwrap_or(u64::MAX)),
                executable: file.executable,
            },
        })
    }

    fn root(&self) -> RootState {
        RootState::Usable
    }

    fn missing_contribution(&self, _root: &OriginatingRoot, _path: &FilePath) -> ReadFailure {
        ReadFailure::from("missing".to_owned())
    }

    fn stat(&self, path: &FilePath) -> Result<FileStat, CorpusError> {
        let Some(file) = self.files.get(path) else {
            return Ok(FileStat::Missing);
        };
        Ok(FileStat::Found(StampedEntry {
            path: path.clone(),
            stamp: Stamp {
                origin: FileOrigin::Given,
                size: FileSize::from(u64::try_from(file.bytes.as_ref().len()).unwrap_or(u64::MAX)),
                executable: file.executable,
            },
        }))
    }

    fn executable(&self, path: &FilePath) -> Result<ExecutablePermission, ReadFailure> {
        self.files
            .get(path)
            .map(|file| file.executable)
            .ok_or_else(|| ReadFailure::from("not found".to_owned()))
    }

    fn observe_entry(&self, path: &Path) -> ObservedEntryState {
        let Some(raw) = path.to_str() else {
            return ObservedEntryState::Unknown;
        };
        if self.files.contains_key(&FilePath::from(raw.to_owned())) {
            ObservedEntryState::File
        } else {
            ObservedEntryState::Missing
        }
    }

    fn observed(&self, _visit: impl FnMut(&Path, ObservedEntryState)) {}
}

/// Simple `PathGlobsPort` accepting all paths when filters are empty.
#[derive(Clone, Copy, Debug, Default)]
struct BddGlobs;

impl PathGlobsPort for BddGlobs {
    type Compiled = Vec<String>;

    fn compile(&self, globs: &[Glob]) -> Result<Self::Compiled, PathGlobsError> {
        Ok(globs.iter().map(|glob| glob.as_ref().to_owned()).collect())
    }

    fn parse(&self, _glob: &Glob) -> Result<(), PathGlobsError> {
        Ok(())
    }

    fn select(
        &self,
        paths: &[FilePath],
        includes: &[&Self::Compiled],
        exclude: &Self::Compiled,
        out: &mut Vec<ListedNumber>,
    ) {
        out.clear();
        for (idx, path) in paths.iter().enumerate() {
            let text = path.as_ref();
            let matched_inc = includes
                .iter()
                .all(|set| set.is_empty() || set.iter().any(|pat| pat == text || pat == "**/*"));
            let excluded = exclude.iter().any(|pat| pat == text);
            if matched_inc && !excluded {
                out.push(ListedNumber::from(u32::try_from(idx).unwrap_or(u32::MAX)));
            }
        }
    }
}

/// Snapshot handle for `BddKeptRun`.
#[derive(Clone, Debug)]
struct BddKeptCall {
    /// Snapshot of kept scopes.
    snapshot: BTreeMap<KeptKey, KeptScope>,
}

impl KeptCall for BddKeptCall {
    fn find(&self, key: &KeptKey) -> KeptLookup {
        match self.snapshot.get(key) {
            Some(scope) => KeptLookup::Hit(scope.whole.clone()),
            None => KeptLookup::Miss,
        }
    }

    fn find_file(&self, scope: &KeptKey, file: &KeptKey) -> KeptLookup {
        self.snapshot
            .get(scope)
            .and_then(|entry| entry.files.get(file))
            .map_or(KeptLookup::Miss, |record| KeptLookup::Hit(record.clone()))
    }
}

/// In-memory `KeptRunPort` for BDD scenarios.
#[derive(Clone, Debug)]
struct BddKeptRun {
    /// Shared kept scopes map.
    scopes: Arc<Mutex<BTreeMap<KeptKey, KeptScope>>>,
    /// Optional lookup error.
    lookup_error: Option<CacheError>,
}

impl KeptRunPort for BddKeptRun {
    type Call<'a>
        = BddKeptCall
    where
        Self: 'a;

    fn lookup(&self) -> Result<Self::Call<'_>, CacheError> {
        if let Some(err) = &self.lookup_error {
            return Err(err.clone());
        }
        let snapshot = self
            .scopes
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone();
        Ok(BddKeptCall { snapshot })
    }

    fn keep<'a, F>(&'a self, _call: Self::Call<'a>, mut changed: F) -> Result<(), CacheError>
    where
        F: FnMut(&mut Vec<ScopeChange>),
    {
        let mut updates = Vec::new();
        changed(&mut updates);
        let mut guard = self.scopes.lock().unwrap_or_else(PoisonError::into_inner);
        for change in updates {
            let _prev = guard.insert(change.key, change.scope);
        }
        Ok(())
    }
}

/// Discard `SessionReportPort` for BDD.
#[derive(Clone, Copy, Debug, Default)]
struct BddSessionReport;

impl SessionReportPort for BddSessionReport {
    fn round(&self, _tally: &RoundTally) {}
}

/// Scripted `RefusalPort` for BDD.
#[derive(Clone, Debug)]
struct BddRefusal {
    /// Scripted answer (`Unspanned` when `None`).
    answer: Option<Refusal>,
}

impl RefusalPort for BddRefusal {
    fn refusal(&self, _query: &RyoQlQuery, _hosted: &[HostedRelation]) -> Refusal {
        self.answer.clone().unwrap_or(Refusal::Unspanned)
    }
}

/// Inline sequential `SchedulerPort` for BDD.
#[derive(Clone, Copy, Debug, Default)]
struct BddScheduler;

impl SchedulerPort for BddScheduler {
    fn workers(&self) -> WorkerCount {
        WorkerCount::from(1_u32)
    }

    fn spread<J, T, F>(&self, jobs: Vec<J>, work: F) -> Result<Spread<T>, SchedulerError>
    where
        J: Send,
        T: Send,
        F: Fn(JobNumber, J) -> T + Sync,
    {
        let mut values = Vec::with_capacity(jobs.len());
        for (idx, job) in jobs.into_iter().enumerate() {
            values.push(work(
                JobNumber::from(u32::try_from(idx).unwrap_or(u32::MAX)),
                job,
            ));
        }
        Ok(Spread { values })
    }

    fn on_owner<T, F>(&self, work: F) -> Result<T, SchedulerError>
    where
        T: Send,
        F: FnOnce() -> T + Send,
    {
        Ok(work())
    }
}

/// Scripted `MemoryPort` for BDD `rows` scenarios.
#[derive(Clone, Debug)]
struct BddMemory {
    /// Scripted budget answer.
    budget: Result<MemoryBytes, MemoryError>,
    /// Scripted resident-bytes answer.
    resident: Result<MemoryBytes, MemoryError>,
    /// Count of `budget()` calls.
    budget_calls: Arc<AtomicUsize>,
}

impl MemoryPort for BddMemory {
    fn budget(&self) -> Result<MemoryBytes, MemoryError> {
        let _prev = self.budget_calls.fetch_add(1_usize, Ordering::SeqCst);
        self.budget.clone()
    }

    fn resident_bytes(&self) -> Result<MemoryBytes, MemoryError> {
        self.resident.clone()
    }
}

/// Shared synchronized queue of scripted heading results.
type HeadingQueue = Arc<Mutex<VecDeque<Result<Vec<Heading>, HeadingError>>>>;

/// Scripted `QueryHeadingsPort` for BDD `rows` scenarios.
#[derive(Clone, Debug)]
struct BddHeadings {
    /// Queued answers popped in query order.
    answers: HeadingQueue,
}

impl QueryHeadingsPort for BddHeadings {
    fn headings(&self, _query: &RyoQlQuery) -> Result<Vec<Heading>, HeadingError> {
        self.answers
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .pop_front()
            .unwrap_or_else(|| Ok(Vec::new()))
    }
}

/// BDD environment for `QueryUseCaseImpl`.
struct BddQueryEnv;

impl QueryEnv for BddQueryEnv {
    type CrossFile = BddCrossFile;
    type Scan = BddScan;
    type Language = BddLanguage;
    type Load = BddLoad;
    type Corpus = BddCorpus;
    type PathGlobs = BddGlobs;
    type KeptRun = BddKeptRun;
    type SessionReport = BddSessionReport;
    type Refusal = BddRefusal;
    type Scheduler = BddScheduler;
    type Instruments = Recorder;
}

/// BDD environment for `RowsUseCaseImpl`.
struct BddRowsEnv;

impl RowsEnv for BddRowsEnv {
    type CrossFile = BddCrossFile;
    type Scan = BddScan;
    type Language = BddLanguage;
    type Load = BddLoad;
    type Corpus = BddCorpus;
    type PathGlobs = BddGlobs;
    type KeptRun = BddKeptRun;
    type SessionReport = BddSessionReport;
    type Refusal = BddRefusal;
    type Scheduler = BddScheduler;
    type Memory = BddMemory;
    type Headings = BddHeadings;
    type Instruments = Recorder;
}

/// Builds a valid minimal RyoQL query projecting `lines`.
fn line_count_query() -> Option<RyoQlQuery> {
    let parsed = RyoQlQuery::try_from(QueryView::from(
        "let rows = select lines from \"filesystem.line-count\";\nemit rows subject lines key(lines);",
    ));
    assert!(parsed.is_ok(), "line_count query must parse");
    parsed.ok()
}

/// Builds a syntactically broken RyoQL query.
fn broken_query() -> Option<RyoQlQuery> {
    let parsed = RyoQlQuery::try_from(QueryView::from("let broken = ???;"));
    assert!(parsed.is_ok(), "broken query must wrap");
    parsed.ok()
}

/// Builds a single-entry rule map from `name` and an optional parsed query.
fn single_rule_map(name: &str, query: Option<RyoQlQuery>) -> BTreeMap<RuleId, NamedQuery> {
    let parsed_id = RuleId::try_from(WrittenText::from(name.to_owned()));
    assert!(parsed_id.is_ok(), "rule id must be valid");
    let mut rules = BTreeMap::new();
    if let (Ok(id), Some(inner)) = (parsed_id, query) {
        let _prev = rules.insert(id, named_query(inner));
    }
    rules
}

/// Builds a [`NamedQuery`] with default settings.
fn named_query(query: RyoQlQuery) -> NamedQuery {
    NamedQuery {
        observations: Vec::new(),
        query,
        applicability: QueryApplicability::Always,
        parameters: BTreeMap::new(),
        include: Vec::new(),
        exclude: Vec::new(),
    }
}

/// Builds a [`QueryRequest`] over in-memory given sources.
fn given_request(rules: BTreeMap<RuleId, NamedQuery>, sources: Vec<(&str, &str)>) -> QueryRequest {
    QueryRequest {
        project_inputs: ProjectAuthorityInputs {
            repository: RepositorySource::FromCorpus,
            inventory: ClosedInventory::FromCorpus,
        },
        given_project_inventory: GivenProjectInventory::default(),
        source_language: SourceLanguage::Recognized,
        root: PathBuf::from("/repo"),
        project_search_scope: ProjectSearchScope::Undeclared,
        rules,
        files: Vec::new(),
        hosted: Vec::new(),
        corpus: Corpus::Given(
            sources
                .into_iter()
                .map(|(path, text)| CaseSource {
                    path: FilePath::from(path.to_owned()),
                    text: SourceText::from(text),
                    executable: ExecutablePermission::PosixNotExecutable,
                })
                .collect(),
        ),
        beside: Vec::new(),
    }
}

/// Executes `world.query_requests` through a fresh `QueryUseCaseImpl` sharing `world.kept_scopes`.
fn bdd_query_run(world: &mut Behavior) {
    let scans = Arc::new(AtomicUsize::new(0_usize));
    let loads = Arc::new(AtomicUsize::new(0_usize));
    let uc = QueryUseCaseImpl::<BddQueryEnv>::new(
        QueryPorts {
            scan: BddScan {
                scans: Arc::clone(&scans),
                mode: world.scan_mode,
                rows_per_file: 1_usize,
            },
            cross_file: BddCrossFile,
            language: BddLanguage,
            load: BddLoad {
                calls: Arc::clone(&loads),
            },
            corpus: BddCorpus::default(),
            path_globs: BddGlobs,
            kept_run: BddKeptRun {
                scopes: Arc::clone(&world.kept_scopes),
                lookup_error: world.lookup_error.clone(),
            },
            session_report: BddSessionReport,
            refusal: BddRefusal {
                answer: world.spanned_refusal.clone(),
            },
            scheduler: BddScheduler,
        },
        Recorder::default(),
    );
    world.query_results = uc.query(world.query_requests.clone());
    world.last_load_calls = loads.load(Ordering::SeqCst);
    world.last_scan_calls = scans.load(Ordering::SeqCst);
}

/// Executes `world.rows_queries` through a `RowsUseCaseImpl`.
fn bdd_rows_run(world: &mut Behavior) {
    let budget_calls = Arc::new(AtomicUsize::new(0_usize));
    let mut files = BTreeMap::new();
    for path in &world.rows_files {
        let fp = FilePath::from(path.clone());
        let _prev = files.insert(
            fp.clone(),
            CorpusFile {
                executable: ExecutablePermission::PosixNotExecutable,
                path: fp,
                bytes: ryo_query::outbound::corpus::types::FileBytes::from(b"data".as_slice()),
            },
        );
    }
    let uc = RowsUseCaseImpl::<BddRowsEnv>::new(
        RowsPorts {
            scan: BddScan {
                scans: Arc::new(AtomicUsize::new(0_usize)),
                mode: BddScanMode::EmitRows,
                rows_per_file: world.rows_per_file,
            },
            cross_file: BddCrossFile,
            language: BddLanguage,
            load: BddLoad {
                calls: Arc::new(AtomicUsize::new(0_usize)),
            },
            corpus: BddCorpus { files },
            path_globs: BddGlobs,
            kept_run: BddKeptRun {
                scopes: Arc::new(Mutex::new(BTreeMap::new())),
                lookup_error: None,
            },
            session_report: BddSessionReport,
            refusal: BddRefusal { answer: None },
            scheduler: BddScheduler,
            memory: BddMemory {
                budget: world.rows_budget.clone(),
                resident: world.rows_resident.clone(),
                budget_calls: Arc::clone(&budget_calls),
            },
            headings: BddHeadings {
                answers: Arc::new(Mutex::new(world.rows_headings.clone().into())),
            },
        },
        Recorder::default(),
    );
    world.rows_result = Some(uc.rows(RunRequest {
        root: PathBuf::from("/repo"),
        queries: world.rows_queries.clone(),
        limit: world.rows_limit,
    }));
    world.rows_memory_budget_calls = budget_calls.load(Ordering::SeqCst);
}

/// The colocated acceptance features of this crate, sorted.
fn features()
-> ::std::result::Result<::std::vec::Vec<::std::path::PathBuf>, ::cargo_metadata::Error> {
    let tests = ::cargo_metadata::MetadataCommand::new()
        .manifest_path(::std::concat!(
            ::std::env!("CARGO_MANIFEST_DIR"),
            "/Cargo.toml"
        ))
        .no_deps()
        .other_options(::std::vec!["--offline".into(), "--locked".into()])
        .exec()?
        .workspace_root
        .join(::std::file!())
        .with_file_name("");
    let inbound = tests.with_file_name("src").join("inbound");
    let mut features = ::std::vec::Vec::new();
    for namespace in ["use_cases", "contracts"] {
        let owners = inbound.join(namespace);
        if !owners.is_dir() {
            continue;
        }
        for owner in ::std::fs::read_dir(owners)? {
            let owner = owner?.path();
            if owner.is_dir() {
                features.push(owner.join("acceptance.feature"));
            }
        }
    }
    features.retain(|path| {
        path.extension()
            .is_some_and(|extension| extension == "feature")
    });
    features.sort();
    Ok(features)
}

/// Fails unless every feature parses, every scenario and outline carries exactly one case word,
/// and the features state a success and a refusal.
fn check(features: &[::std::path::PathBuf]) -> ::std::vec::Vec<usize> {
    ::std::assert!(!features.is_empty(), "no acceptance features discovered");
    let parsed = features
        .iter()
        .map(|feature| {
            ::cucumber::gherkin::Feature::parse_path(
                feature,
                ::cucumber::gherkin::GherkinEnv::default(),
            )
            .map_err(::std::boxed::Box::new)
        })
        .collect::<::std::result::Result<::std::vec::Vec<_>, _>>();
    ::std::assert!(parsed.is_ok(), "every feature parses");
    let scenarios = parsed
        .iter()
        .flatten()
        .flat_map(|feature| {
            feature
                .scenarios
                .iter()
                .chain(feature.rules.iter().flat_map(|rule| rule.scenarios.iter()))
        })
        .collect::<::std::vec::Vec<_>>();
    ::std::assert!(
        scenarios.iter().all(|scenario| !scenario.steps.is_empty()),
        "every scenario has executable steps"
    );
    ::std::assert!(
        scenarios.iter().all(|scenario| {
            (!matches!(
                scenario.keyword.as_str(),
                "Scenario Outline" | "Scenario Template"
            ) || !scenario.examples.is_empty())
                && scenario.examples.iter().all(|examples| {
                    examples
                        .table
                        .as_ref()
                        .is_some_and(|table| table.rows.len() > 1)
                })
        }),
        "every outline and Examples table has a data row"
    );
    let words = ["succeeds", "refuses", "fails", "rejects"];
    let one_word_each = scenarios.iter().all(|scenario| {
        scenario
            .tags
            .iter()
            .filter(|tag| words.contains(&tag.as_str()))
            .count()
            == 1
    });
    ::std::assert!(
        one_word_each,
        "every scenario and outline carries exactly one of @succeeds, @refuses, @fails, @rejects"
    );
    for word in ["succeeds", "refuses"] {
        let stated = scenarios
            .iter()
            .any(|scenario| scenario.tags.iter().any(|tag| tag == word));
        ::std::assert!(stated, "the features have a @{word} scenario");
    }
    parsed
        .iter()
        .flatten()
        .map(|feature| {
            let expanded = ::cucumber::feature::Ext::expand_examples(feature.clone());
            ::std::assert!(expanded.is_ok(), "every outline expands");
            expanded
                .iter()
                .map(|feature| {
                    let background = feature
                        .background
                        .as_ref()
                        .map_or(0, |background| background.steps.len());
                    let direct: usize = feature
                        .scenarios
                        .iter()
                        .map(|scenario| scenario.steps.len() + background)
                        .sum();
                    let rules: usize = feature
                        .rules
                        .iter()
                        .map(|rule| {
                            let background = background
                                + rule
                                    .background
                                    .as_ref()
                                    .map_or(0, |background| background.steps.len());
                            rule.scenarios
                                .iter()
                                .map(|scenario| scenario.steps.len() + background)
                                .sum::<usize>()
                        })
                        .sum();
                    ::std::assert!(direct + rules > 0, "every feature has executable scenarios");
                    direct + rules
                })
                .sum()
        })
        .collect()
}

/// Runs one feature, failing on a skipped step, on a failed step and when no step passed.
async fn run(feature: ::std::path::PathBuf, expected_steps: usize) {
    let result = <Behavior as ::cucumber::World>::cucumber()
        .with_default_cli()
        .fail_on_skipped()
        .run(feature)
        .await;
    let failed = ::cucumber::writer::Stats::<Behavior>::execution_has_failed(&result);
    let some_passed = ::cucumber::writer::Stats::<Behavior>::passed_steps(&result) != 0;
    ::std::assert!(!failed, "a step failed or was skipped");
    ::std::assert!(some_passed, "no step passed");
    ::std::assert_eq!(
        ::cucumber::writer::Stats::<Behavior>::passed_steps(&result),
        expected_steps,
        "every discovered scenario and example must execute"
    );
}

#[::tokio::main(flavor = "current_thread")]
async fn main() -> ::std::result::Result<(), ::cargo_metadata::Error> {
    let features = features()?;
    let expected = check(&features);
    for (feature, expected_steps) in features.into_iter().zip(expected) {
        run(feature, expected_steps).await;
    }
    Ok(())
}
