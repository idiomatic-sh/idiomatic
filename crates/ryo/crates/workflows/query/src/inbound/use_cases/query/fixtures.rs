//! Local self-contained fakes for `query` use-case unit proofs (zero `ryo_store` dependency).

use crate::application::pipeline::types::{CaseSource, Corpus, NamedQuery, QueryRequest};
use crate::domain::admit::types::{QueryApplicability, SourceLanguage};
use crate::domain::route::types::{RequestHosts, SourceText};
use crate::inbound::use_cases::query::use_case::{QueryEnv, QueryPorts, QueryUseCaseImpl};
use crate::outbound::corpus::fixtures::fake::CorpusFake;
use crate::outbound::corpus::types::{
    ClosedInventory, ExecutablePermission, ProjectAuthorityInputs, RepositorySource,
};
use crate::outbound::kept_run::fixtures::fake::KeptRunFake;
use crate::outbound::load::interface::LoadPort;
use crate::outbound::load::types::LoadGroups;
use crate::outbound::path_globs::fixtures::fake::PathGlobsFake;
use crate::outbound::refusal::fixtures::fake::RefusalFake;
use crate::outbound::scheduler::fixtures::fake::SchedulerFake;
use crate::outbound::scheduler::types::WorkerCount;
use crate::outbound::session_report::fixtures::fake::SessionReportFake;
use instrumentation::recording::Recorder;
use ryo_engine::{
    AnswerWords, ClosedPopulations, CrossFile, CrossFileAnswer, CrossFileAnswers, CrossFileError,
    CrossFileRun, CrossFileSink, FileAnswers, Handover, Handovers, JobRules, OpenCounters,
    PartialCause, PartialPlace, PartialRead, PartialRelation, ProjectInputs, ProjectPopulation,
    RuleAnswer, RuleCount, RuleOutcome, Scan, ScanCounters, ScanFile, ScanInputs, ScanResult,
    ScanWorkers, WorkerState,
};
use ryo_language::{
    FilePath, FileProject, GivenProjectInventory, LanguageConnection, LanguageError, LanguagePort,
    LinkedNames, ManifestReading, ProjectAnswer, ProjectEntries, ProjectSearchScope, ProjectToRead,
    SymbolTableService, UnknownReasons,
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
    CatalogService, DescriptionService, KindVocabularies, RelationName, RowWriter, TermsService,
};
use ryo_ryoql::parse::service::ParseService;
use ryo_ryoql::syntax::service::{SyntaxEnv, SyntaxService};
use ryo_ryoql::{QueryView, RyoQlQuery};
use ryo_table::{
    AnswerLocation, AnswerWrite, CellKind, CellWord, ColumnNumber, ColumnRead, Count,
    FileRenumbering, KeyReach, MatchedRows, PackTables, PackedColumn, PopulationEquality, RowCount,
    RowHit, RowNumber, Shape, StoredRead, TableColumns, TableError, TableFill, TableRead,
    TableWrite, Tables, WordMap, WordRenumbering, WorkerShare,
};
use ryo_tree::LocateService;
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

/// Compact in-memory `StoredRead` answer table holding explicit rows and `(line, col)` pairs.
#[derive(Clone, Debug, Default)]
pub(crate) struct FakeAnswers {
    /// Column kinds excluding trailing line/column coordinates.
    pub(crate) kinds: Vec<CellKind>,
    /// Rows of `(payload_cells, line, column)`.
    pub(crate) rows: Vec<(Vec<CellWord>, u32, u32)>,
}

impl StoredRead for FakeAnswers {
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

/// Minimal in-memory `Tables` test double with real `FakeAnswers`.
#[derive(Clone, Debug, Default)]
pub(crate) struct FakeStore;

/// Minimal column cursor for `FakeStore`.
#[derive(Clone, Copy, Debug)]
pub(crate) struct FakeCursor;

impl ColumnRead for FakeCursor {
    fn at(&self, _row: RowNumber) -> CellWord {
        CellWord::from(u64::MAX)
    }
}

/// Minimal table reader for `FakeStore`.
#[derive(Clone, Copy, Debug)]
pub(crate) struct FakeReader;

impl StoredRead for FakeReader {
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

impl TableColumns for FakeReader {
    type Cursor<'c>
        = FakeCursor
    where
        Self: 'c;
    fn column(&self, _column: ColumnNumber) -> Self::Cursor<'_> {
        FakeCursor
    }
}

impl TableRead for FakeReader {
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

/// Minimal writer/filler for `FakeStore`.
#[derive(Default)]
pub(crate) struct FakeWriter;

impl TableFill for FakeWriter {
    fn take(&mut self) -> Vec<CellWord> {
        Vec::new()
    }
    fn column(&mut self, _cells: Vec<CellWord>) {}
}

impl TableWrite for FakeWriter {
    type Table = FakeAnswers;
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
        FakeAnswers::default()
    }
}

impl AnswerWrite for FakeWriter {
    type Table = FakeAnswers;
    fn answer(&mut self, _words: Box<[CellWord]>, _location: AnswerLocation) {}
    fn finish(self) -> Self::Table {
        FakeAnswers::default()
    }
}

impl PackTables for FakeStore {
    type Table = FakeAnswers;
    type Packed = FakeAnswers;
    fn columns<'t>(&self, _table: &'t Self::Table) -> impl TableColumns + Copy + 't + use<'t>
    where
        Self: 't,
    {
        FakeReader
    }
    fn pack(
        &mut self,
        _table: &Self::Table,
        _origin: CellWord,
        _columns: impl IntoIterator<Item = PackedColumn, IntoIter: ExactSizeIterator>,
    ) -> Result<Self::Packed, TableError> {
        Ok(FakeAnswers::default())
    }
}

impl Tables for FakeStore {
    type Reader<'t>
        = FakeReader
    where
        Self: 't;
    fn read<'t>(&self, _table: &'t Self::Table) -> Self::Reader<'t>
    where
        Self: 't,
    {
        FakeReader
    }
    type Prepared = Shape;
    type Writer = FakeWriter;
    type Filler = FakeWriter;
    type Answers = FakeAnswers;
    type AnswerWriter = FakeWriter;
    type Pieces<'t>
        = core::iter::Empty<FakeReader>
    where
        Self: 't;
    type Validated = FakeAnswers;
    type DistinctKeys = core::iter::Empty<CellWord>;
    fn prepare(&mut self, shape: &Shape) -> Self::Prepared {
        shape.clone()
    }
    fn write(&mut self, _shape: &Self::Prepared, _room: RowCount) -> Self::Writer {
        FakeWriter
    }
    fn write_prefix(&mut self, _shape: &Self::Prepared, _source: &impl StoredRead) -> Self::Writer {
        FakeWriter
    }
    fn write_retained(&mut self, _shape: &Self::Prepared, _room: RowCount) -> Self::Writer {
        FakeWriter
    }
    fn write_filled(&mut self, _shape: &Self::Prepared) -> Self::Filler {
        FakeWriter
    }
    fn filled(&mut self, _fill: Self::Filler) -> Result<Self::Validated, TableError> {
        Ok(FakeAnswers::default())
    }
    fn raw<'t>(&self, _slot: &'t Self::Validated) -> impl TableColumns + Copy + 't + use<'t>
    where
        Self: 't,
    {
        FakeReader
    }
    fn bind_words(&mut self, _slot: &Self::Validated, _make: impl FnOnce() -> WordMap) {}
    fn bound(&self, _slot: &Self::Validated) -> Self::Table {
        FakeAnswers::default()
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
        Ok(FakeAnswers::default())
    }
    fn write_answers(&mut self, _shape: &Self::Prepared, _room: RowCount) -> Self::AnswerWriter {
        FakeWriter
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

/// Scripted per-file scan behavior for `FakeScan`.
#[derive(Clone, Debug)]
pub(crate) enum ScanBehavior {
    /// Emit one row per scanned file carrying the file's byte length as a number at `(1, 1)`.
    EmitByteLength,
}

/// Worker scratch handle for `FakeScan`.
#[derive(Debug)]
pub(crate) struct FakeScratch;

impl WorkerState for FakeScratch {
    fn open_counters(&self) -> OpenCounters {
        OpenCounters::default()
    }
    fn close(self) {}
}

/// Self-contained fake [`Scan`] counting scan invocations and emitting deterministic rows.
#[derive(Clone, Debug)]
pub(crate) struct FakeScan {
    /// Total file scans observed.
    pub(crate) scans: Arc<AtomicUsize>,
    /// Scripted answer behavior.
    pub(crate) behavior: ScanBehavior,
}

impl FakeScan {
    /// Builds a scan fake with custom scripted behavior.
    pub(crate) fn with_behavior(behavior: ScanBehavior) -> Self {
        Self {
            scans: Arc::new(AtomicUsize::new(0_usize)),
            behavior,
        }
    }
}

impl ScanWorkers for FakeScan {
    type Locate = LocateService<Recorder>;
    type Store = FakeStore;
    type Host = RequestHosts;
    type Project = ProjectPopulation<FakeAnswers, Recorder, SymbolTableService>;
    type Shared<'p>
        = ()
    where
        Self::Host: 'p;
    type Scratch<'s>
        = FakeScratch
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
        FakeScratch
    }
}

impl Scan for FakeScan {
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
            let answer = match &self.behavior {
                ScanBehavior::EmitByteLength => RuleAnswer::Rows {
                    rows: FakeAnswers {
                        kinds: vec![CellKind::Number],
                        rows: vec![(vec![CellWord::from(byte_len)], 1_u32, 1_u32)],
                    },
                    words: AnswerWords::new(),
                    partial: Vec::new(),
                },
            };
            findings.rules.push(RuleOutcome {
                binding: enabled.binding,
                answer,
            });
        }

        ScanResult {
            counters: ScanCounters {
                files_lent: Count::from(1_usize),
                evaluated: RuleCount::from(
                    u64::try_from(file.rules.rules.len()).unwrap_or(u64::MAX),
                ),
                ..ScanCounters::default()
            },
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

/// Self-contained fake [`CrossFile`] emitting scripted cross-file answers when called.
#[derive(Clone, Debug, Default)]
pub(crate) struct FakeCrossFile {
    /// Total cross-file calls observed.
    pub(crate) calls: Arc<AtomicUsize>,
    /// Optional row value emitted for each cross-file rule.
    pub(crate) emit_number: Option<u64>,
}

impl CrossFile for FakeCrossFile {
    type Store = FakeStore;
    type Host = RequestHosts;
    type Instruments = Recorder;
    type Symbols = SymbolTableService;

    fn project_population<O>(
        &self,
        _programs: &ryo_programs::Programs,
        _selected: &[RuleOrdinal],
        inputs: ProjectInputs<'_, O>,
    ) -> ProjectPopulation<FakeAnswers, Recorder, SymbolTableService>
    where
        O: FileProject,
    {
        struct FakeCrossFileEnv;
        impl ryo_engine::CrossFileEnv for FakeCrossFileEnv {
            type Language = FakeLanguage;
            type Stores = FakeStoreFactory;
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
            type Missing = DummyMissing;
            type Instruments = Recorder;
        }
        let rec = Recorder::default();
        let service =
            ryo_engine::CrossFileService::new(ryo_engine::CrossFileParts::<FakeCrossFileEnv> {
                language: FakeLanguage,
                stores: FakeStoreFactory,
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
                missing: DummyMissing,
                instruments: rec,
            });
        let dummy_programs = ryo_programs::programs(
            ryo_symbols::FrozenDictionary::default(),
            ryo_symbols::TextId::from(0_u32),
            Vec::new(),
            Vec::new(),
        );
        service.project_population(&dummy_programs, &[], inputs)
    }

    fn receive(&self, _handover: &mut Handover<Self::Store>) {}

    fn cross_file<O>(
        &self,
        run: CrossFileRun<'_, Self::Host, O>,
        _handed: Handovers<Self::Store>,
        _retained: &mut ClosedPopulations<FakeAnswers>,
    ) -> Result<CrossFileAnswers<Self::Store>, CrossFileError>
    where
        O: FileProject,
    {
        let _prev = self.calls.fetch_add(1_usize, Ordering::SeqCst);
        let mut rules = Vec::new();
        if let Some(number) = self.emit_number {
            for req in run.requests {
                for closed in req.rules {
                    rules.push(CrossFileAnswer {
                        request: req.request,
                        rule: closed.rule,
                        answer: RuleAnswer::Rows {
                            rows: FakeAnswers {
                                kinds: vec![CellKind::Number],
                                rows: vec![(vec![CellWord::from(number)], 2_u32, 3_u32)],
                            },
                            words: AnswerWords::new(),
                            partial: Vec::new(),
                        },
                        skipped: Box::new([]),
                        partial: Box::new([ryo_engine::CrossFilePartial {
                            at: PartialPlace::Repository,
                            read: PartialRead {
                                relation: PartialRelation::Named(RelationName::from(
                                    "cf_rel".to_owned(),
                                )),
                                cause: PartialCause::from("repo partial".to_owned()),
                                lacking: ryo_relations::Missing::Any,
                            },
                        }]),
                    });
                }
            }
        }
        Ok(CrossFileAnswers {
            rules,
            unread: Box::new([]),
            dependencies: Vec::new(),
        })
    }
}

/// Minimal `StoreFactory` for empty population construction in `FakeCrossFile`.
#[derive(Clone, Debug, Default)]
struct FakeStoreFactory;

impl ryo_table::StoreFactory for FakeStoreFactory {
    type Store = FakeStore;
    fn worker(&self, _share: WorkerShare) -> Self::Store {
        FakeStore
    }
}

/// Minimal `MissingContribution` helper for empty population construction.
#[derive(Clone, Debug, Default)]
struct DummyMissing;

impl ryo_engine::MissingContribution for DummyMissing {
    fn missing_contribution(
        &self,
        _root: &ryo_language::RootPath,
        _path: &FilePath,
    ) -> ryo_language::ToolMessage {
        ryo_language::ToolMessage::from("missing".to_owned())
    }
}

/// Minimal `LanguagePort` with no linked languages.
#[derive(Clone, Debug, Default)]
pub(crate) struct FakeLanguage;

impl LanguagePort for FakeLanguage {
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

/// Environment wiring the real kernel `LoadService` inside `RealKernelLoad`.
struct KernelLoadEnv;

impl SyntaxEnv for KernelLoadEnv {
    type Instruments = Recorder;
}

impl LowerEnv for KernelLoadEnv {
    type Compare = CompareService<Recorder>;
    type Catalog = CatalogService;
    type Description = DescriptionService;
    type Terms = TermsService;
    type Operators = OperatorCatalogService<Recorder>;
    type Passes = PassesService<Recorder>;
    type Partition = PartitionService<Recorder>;
    type Instruments = Recorder;
}

impl LoadEnv for KernelLoadEnv {
    type Parse = ParseService<SyntaxService<Self>, Recorder>;
    type Lower = LowerService<Self>;
    type Prepare = PrepareService<KernelsService<CompareService<Recorder>, Recorder>, Recorder>;
    type Terms = TermsService;
    type Instruments = Recorder;
}

/// Real kernel-backed `LoadPort` test double counting every `LoadPort::load` invocation.
#[derive(Clone, Debug)]
pub(crate) struct CountingKernelLoad {
    /// Total `LoadPort::load` envelope calls observed.
    pub(crate) calls: Arc<AtomicUsize>,
}

impl CountingKernelLoad {
    /// Builds a fresh kernel-backed loader with zero recorded calls.
    pub(crate) fn new() -> Self {
        Self {
            calls: Arc::new(AtomicUsize::new(0_usize)),
        }
    }
}

impl LoadPort for CountingKernelLoad {
    fn load(&self, groups: LoadGroups<'_>) -> Vec<LoadedRules> {
        let _prev = self.calls.fetch_add(1_usize, Ordering::SeqCst);
        let rec = Recorder::default();
        let syntax = SyntaxService::<KernelLoadEnv>::new(rec.clone());
        let parse = ParseService::new(syntax, rec.clone());
        let lower = LowerService::<KernelLoadEnv>::new(LowerParts {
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
        let loader = LoadService::<KernelLoadEnv>::new(parse, lower, prepare, TermsService, rec);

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

/// Static test environment for [`QueryUseCaseImpl`].
pub(crate) struct TestQueryEnv;

impl QueryEnv for TestQueryEnv {
    type CrossFile = FakeCrossFile;
    type Scan = FakeScan;
    type Language = FakeLanguage;
    type Load = CountingKernelLoad;
    type Corpus = CorpusFake;
    type PathGlobs = PathGlobsFake;
    type KeptRun = KeptRunFake;
    type SessionReport = SessionReportFake;
    type Refusal = RefusalFake;
    type Scheduler = SchedulerFake;
    type Instruments = Recorder;
}

/// Parses a valid minimal RyoQL query projecting a single `lines` number column.
pub(crate) fn line_count_query() -> RyoQlQuery {
    RyoQlQuery::try_from(QueryView::from(
        "let rows = select lines from \"filesystem.line-count\";\nemit rows subject lines key(lines);",
    ))
    .expect("line_count query must parse")
}

/// Parses a syntactically broken query that `LoadService` refuses.
pub(crate) fn broken_query() -> RyoQlQuery {
    RyoQlQuery::try_from(QueryView::from("let broken = ???;"))
        .expect("non-blank broken query wraps into RyoQlQuery")
}

/// Builds a valid [`RuleId`] from a string literal.
pub(crate) fn rule_id(name: &str) -> RuleId {
    RuleId::try_from(WrittenText::from(name.to_owned())).expect("rule id must be valid")
}

/// Builds a [`QueryRequest`] over in-memory given sources.
pub(crate) fn given_request(
    rules: BTreeMap<RuleId, NamedQuery>,
    sources: Vec<(&str, &str)>,
) -> QueryRequest {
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

/// Builds one [`NamedQuery`] with default settings.
pub(crate) fn named_query(query: RyoQlQuery) -> NamedQuery {
    NamedQuery {
        observations: Vec::new(),
        query,
        applicability: QueryApplicability::Always,
        parameters: BTreeMap::new(),
        include: Vec::new(),
        exclude: Vec::new(),
    }
}

/// Bundle returned by [`build_use_case`] exposing fakes and counters for assertions.
pub(crate) struct QueryHarness {
    /// Subject under test.
    pub(crate) use_case: QueryUseCaseImpl<TestQueryEnv>,
    /// Shared scan counter.
    pub(crate) scans: Arc<AtomicUsize>,
    /// Shared load counter.
    pub(crate) loads: Arc<AtomicUsize>,
}

/// Constructs a [`QueryUseCaseImpl`] wired with `workers`, `kept`, `refusal`, and `behavior`.
pub(crate) fn build_use_case(
    workers: u32,
    kept: KeptRunFake,
    refusal: RefusalFake,
    behavior: ScanBehavior,
) -> QueryHarness {
    let scan = FakeScan::with_behavior(behavior);
    let scans = Arc::clone(&scan.scans);
    let load = CountingKernelLoad::new();
    let loads = Arc::clone(&load.calls);
    let use_case = QueryUseCaseImpl::<TestQueryEnv>::new(
        QueryPorts {
            scan,
            cross_file: FakeCrossFile::default(),
            language: FakeLanguage,
            load,
            corpus: CorpusFake::from_files(Vec::new()),
            path_globs: PathGlobsFake,
            kept_run: kept,
            session_report: SessionReportFake::default(),
            refusal,
            scheduler: SchedulerFake::with_workers(WorkerCount::from(workers)),
        },
        Recorder::default(),
    );
    QueryHarness {
        use_case,
        scans,
        loads,
    }
}
