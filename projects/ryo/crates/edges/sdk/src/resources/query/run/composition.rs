// ignore: idiomatic.arch/file-length - single SDK composition root uniting Linter and Runner zero-erasure static wiring

//! Single production composition root wiring `Linter::new`, `Linter::instrumented`,
//! `Runner::new`, and `Runner::instrumented` with once-built shared services and zero-erasure
//! static wiring.

use super::connections::{
    DefaultScheduler, QueryRunConnections, SequentialScheduler, WorkerPool, canonical_root_key,
};
use super::constants::{COUNT_ROWS_IN, COUNT_ROWS_OUT, POINT_LINTER_LINT, POINT_LINTER_NEW};
use super::corpus::{
    DiskCorpusFactory, RootEntry, RootedQuery, RoundDiskCorpus, SdkDiskCorpusFactory,
    SdkMissingContribution,
};
use super::headings::{
    FixedBudgetMemory, SdkHeadings, SdkRefusal, SharedMemory, collect_named_declarations,
};
use super::openers::{RegisteredOpeners, SharedScan};
use super::types::{Linter, RunExecutor, Runner};
use crate::domain::cache::types::{InProcessStore, KeptRun, SharedKeptRun};
use crate::domain::capacity::types::ClosedSpreadScheduler;
use crate::domain::language::types::{LanguageRegistrations, WorkerFactories};
use crate::domain::wiring::types::{SdkSyntaxEnv, SharedCheck, SharedLower, SharedSyntax};
use core::marker::PhantomData;
use instrumentation::{
    CountAmount, CountName, Instruments, MeasurementCount, Off as InstrumentsOff, PointName,
    count_literal, point_literal,
};
use ryo_engine::{
    ClausesService, ClosedPopulations, CrossFile, CrossFileAnswers, CrossFileEnv, CrossFileError,
    CrossFileParts, CrossFileRun, CrossFileService, ExactService, Handover, Handovers,
    MissingContribution, PriceService, ProjectInputs, ProjectPopulation, RuleBudget, ScanEnv,
    ScanParts, ScanService, Screen, ScreenEnv, ScreenFile, ScreenParts, ScreenRequirements,
    ScreenScratch, ScreenService, ScreenTarget, ScreeningPassEnv, ScreeningPassService, Screens,
    UnboundedBudget, Verdict, WitnessRunService,
};
use ryo_language::{
    FilePath, FileProject, GivenProjectInventory, Intern, LanguageConnection, LanguageError,
    LanguagePort, LanguagePortService, Languages, LinkedNames, ManifestReading, ProjectAnswer,
    ProjectEntries, ProjectToRead, RootPath, SymbolTableService, Symbols, UnknownReasons,
};
use ryo_operators::run::service::WorkerStores;
use ryo_operators::{
    CompareService, KernelsService, OperatorCatalogService, PrepareService, RuleOrdinal,
    RunService, StopsService,
};
use ryo_plan::lower::service::{LowerEnv, LowerParts};
use ryo_plan::partition::service::PartitionService;
use ryo_plan::passes::service::PassesService;
use ryo_plan::{ArgumentsService, OperatorsService, ParsersService, TextOpsService};
use ryo_plan::{BindingNumber, LowerService};
use ryo_programs::bind::service::BindEnv;
use ryo_programs::load::service::LoadEnv;
use ryo_programs::{BindService, BoundPrograms, LoadService, LoadedRules, Programs};
use ryo_query::inbound::use_cases::query::interface::QueryUseCase;
use ryo_query::inbound::use_cases::rows::interface::RowsUseCase as _;
use ryo_query::outbound::load::types::{LoadGroups, PackCachePolicy};
use ryo_query::outbound::path_globs::types::{Glob, GlobPathOrdinal, SortedPaths};
use ryo_query::outbound::scheduler::types::{JobCount, JobNumber, Spread};
use ryo_query::{
    CachePort, CorpusPort, LoadPort, MemoryBudget, MemoryPort, Message, PathGlobsError,
    PathGlobsPort, Port, QueryEnv, QueryError, QueryHeadingsPort, QueryPorts, QueryReport,
    QueryRequest, ReadFailure, Refusal, RefusalPort, RequestHosts, ResidentBudget, RoundTally,
    RowsEnv, RowsError, RowsPorts, RunReport, RunRequest, SchedulerCrossFileSpread, SchedulerError,
    SchedulerPort, SessionReportPort, SkippedDirectories, WorkerCount,
};
use ryo_relations::catalog::service::CatalogReader;
use ryo_relations::description::service::DescriptionReader;
use ryo_relations::terms::service::VocabularyReader;
use ryo_relations::{
    CatalogService, DescriptionService, HostedRelation, KindVocabularies, RowWriter, TermsService,
};
use ryo_ryoql::check::service::CheckEnv;
use ryo_ryoql::{CheckService, ParseService, RyoQlQuery, SyntaxService};
use ryo_store::column_pool::interface::ColumnPool;
use ryo_store::tables::concepts::answer_rows::service::AnswerService;
use ryo_store::tables::concepts::distinct::service::DistinctService;
use ryo_store::tables::concepts::kept_indexes::service::IndexService;
use ryo_store::tables::concepts::packed_table::service::ReceiveService;
use ryo_store::tables::concepts::packed_words::service::WordEncoder;
use ryo_store::tables::concepts::population::service::PopulationService;
use ryo_store::tables::concepts::prepared_shape::service::ShapeService;
use ryo_store::tables::concepts::store::service::PackService;
use ryo_store::tables::concepts::store::types::StoreParts;
use ryo_store::tables::concepts::stores::interface::WorkerBuilder;
use ryo_store::tables::concepts::stores::types::WorkerLease;
use ryo_store::tables::concepts::worker_column::service::ColumnService;
use ryo_store::tables::concepts::worker_room::service::RoomService;
use ryo_store::tables::concepts::worker_room::types::WorkerRoom;
use ryo_store::tables::concepts::worker_table::service::TableService;
use ryo_store::tables::concepts::worker_writer::service::WriterService;
use ryo_store::tables::service::StoreService;
use ryo_store::{ColumnPoolService, PackedTable, Stores};
use ryo_table::PackTables;
use ryo_tree::LocateService;
use ryo_validate::inbound::use_cases::validate::service::ValidationLanguagesService;
use std::rc::Rc;
use std::sync::Arc;

/// Checker dependencies selected for this entry.
#[derive(Debug)]
pub(super) struct SdkCheckEnv<K>(PhantomData<K>);

impl<K: Instruments> CheckEnv for SdkCheckEnv<K> {
    type Syntax = SharedSyntax<SyntaxService<SdkSyntaxEnv<K>>>;
    type Catalog = CatalogService;
    type Operators = OperatorCatalogService<K>;
    type Instruments = K;
    type Conditions = ryo_ryoql::ConditionSitesService<Self::Instruments>;
    type ObservationInputs = ryo_ryoql::ObservationInputsService<Self::Instruments>;
    type Validation =
        ryo_ryoql::ValidationService<Self::Catalog, Self::Operators, Self::Instruments>;
}

/// Plan lowering dependencies selected for this entry.
#[derive(Debug)]
pub(super) struct SdkLowerEnv<K>(PhantomData<K>);

impl<K: Instruments> LowerEnv for SdkLowerEnv<K> {
    type Catalog = CatalogService;
    type Operators = OperatorCatalogService<K>;
    type Expand = ryo_plan::ExpansionService<
        Self::Catalog,
        Self::Operators,
        ArgumentsService<K>,
        OperatorsService<
            ArgumentsService<K>,
            ParsersService<ArgumentsService<K>, K>,
            TextOpsService<ArgumentsService<K>, ParsersService<ArgumentsService<K>, K>, K>,
            K,
        >,
        K,
    >;
    type KindCheck = ryo_plan::KindCheckService<CatalogService, CompareService<K>, K>;
    type Typing = ryo_plan::TypingService<
        CatalogReader<CatalogService, K>,
        DescriptionReader<DescriptionService, K>,
        VocabularyReader<K>,
        K,
    >;
    type Passes = PassesService<K>;
    type Partition = PartitionService<K>;
    type Instruments = K;
}

/// Wire the expansion policies used by the runner and its headings parity check.
pub(super) fn expansion<K>(
    operators: OperatorCatalogService<K>,
    kit: K,
) -> <SdkLowerEnv<K> as LowerEnv>::Expand
where
    K: Instruments,
{
    let arguments = ArgumentsService::new(kit.clone());
    let parsers = ParsersService::new(arguments.clone(), kit.clone());
    let text = TextOpsService::new(arguments.clone(), parsers.clone(), kit.clone());
    let calls = OperatorsService::new(arguments.clone(), parsers, text, kit.clone());
    ryo_plan::ExpansionService::new(CatalogService, operators, arguments, calls, kit)
}

impl<I: Instruments> SchedulerPort for DefaultScheduler<I> {
    fn spread<J, T, F>(&self, jobs: Vec<J>, work: F) -> Result<Spread<T>, SchedulerError>
    where
        J: Send,
        T: Send,
        F: Fn(JobNumber, J) -> T + Sync,
    {
        ryo_query::outbound::scheduler::factory::rayon_over(
            self.connection.inner(),
            self.kit.clone(),
        )
        .spread(jobs, work)
    }

    fn on_owner<T, F>(&self, work: F) -> Result<T, SchedulerError>
    where
        T: Send,
        F: FnOnce() -> T + Send,
    {
        ryo_query::outbound::scheduler::factory::rayon_over(
            self.connection.inner(),
            self.kit.clone(),
        )
        .on_owner(work)
    }

    fn spread_workers<T, F>(&self, limit: JobCount, work: F) -> Result<Spread<T>, SchedulerError>
    where
        T: Send,
        F: Fn(JobNumber, JobCount) -> T + Sync,
    {
        ryo_query::outbound::scheduler::factory::rayon_over(
            self.connection.inner(),
            self.kit.clone(),
        )
        .spread_workers(limit, work)
    }
}

impl<I: Instruments> SchedulerPort for SequentialScheduler<I> {
    fn spread<J, T, F>(&self, jobs: Vec<J>, work: F) -> Result<Spread<T>, SchedulerError>
    where
        J: Send,
        T: Send,
        F: Fn(JobNumber, J) -> T + Sync,
    {
        ryo_query::outbound::scheduler::factory::sequential(self.kit.clone()).spread(jobs, work)
    }

    fn on_owner<T, F>(&self, work: F) -> Result<T, SchedulerError>
    where
        T: Send,
        F: FnOnce() -> T + Send,
    {
        ryo_query::outbound::scheduler::factory::sequential(self.kit.clone()).on_owner(work)
    }

    fn spread_workers<T, F>(&self, limit: JobCount, work: F) -> Result<Spread<T>, SchedulerError>
    where
        T: Send,
        F: Fn(JobNumber, JobCount) -> T + Sync,
    {
        ryo_query::outbound::scheduler::factory::sequential(self.kit.clone())
            .spread_workers(limit, work)
    }
}

/// Drop guard guaranteeing `Instruments::leave` runs even if the wrapped query panics.
pub(super) struct LintLeaveGuard<'a, K: Instruments> {
    /// Measuring kit owning the entered span.
    pub(super) kit: &'a K,
    /// Active start token, taken once when leaving.
    pub(super) start: Option<K::Start>,
    /// Input request count.
    pub(super) rows_in: CountAmount,
    /// Output answer count (0 if unwinding due to a panic).
    pub(super) rows_out: CountAmount,
}

/// Closed instrumentation point vocabulary emitted by SDK `Linter` composition and rounds.
#[derive(Clone, Copy, Debug)]
pub(super) enum SdkRunPoint {
    /// Emitted around `Linter` construction.
    LinterNew,
    /// Emitted around non-empty `Linter::lint` rounds.
    LinterLint,
}

impl From<SdkRunPoint> for PointName {
    fn from(point: SdkRunPoint) -> Self {
        match point {
            SdkRunPoint::LinterNew => const { point_literal(POINT_LINTER_NEW) },
            SdkRunPoint::LinterLint => const { point_literal(POINT_LINTER_LINT) },
        }
    }
}

/// Closed instrumentation counter vocabulary emitted by SDK `Linter::lint`.
#[derive(Clone, Copy, Debug)]
enum SdkRunCount {
    /// Number of input query requests entering `Linter::lint`.
    RowsIn,
    /// Number of output query reports leaving `Linter::lint`.
    RowsOut,
}

impl From<SdkRunCount> for CountName {
    fn from(count: SdkRunCount) -> Self {
        match count {
            SdkRunCount::RowsIn => const { count_literal(COUNT_ROWS_IN) },
            SdkRunCount::RowsOut => const { count_literal(COUNT_ROWS_OUT) },
        }
    }
}

impl<K: Instruments> Drop for LintLeaveGuard<'_, K> {
    fn drop(&mut self) {
        if let Some(start) = self.start.take() {
            self.kit.leave(
                start,
                &[
                    MeasurementCount {
                        name: CountName::from(SdkRunCount::RowsIn),
                        value: self.rows_in,
                    },
                    MeasurementCount {
                        name: CountName::from(SdkRunCount::RowsOut),
                        value: self.rows_out,
                    },
                ],
            );
        }
    }
}

/// Measuring wrapper implementing [`QueryUseCase`] for `Linter`: skips empty batches immediately
/// and records `sdk.linter.lint` with `rows_in` and `rows_out` counts for every non-empty round.
#[derive(Debug)]
pub(super) struct Measured<U, K> {
    /// Inner query use case receiving each non-empty round once.
    pub(super) inner: U,
    /// Measuring kit injected at `Linter::new` or `Linter::instrumented`.
    pub(super) kit: K,
}

impl<U: QueryUseCase, K: Instruments> QueryUseCase for Measured<U, K> {
    fn query(&self, requests: Vec<QueryRequest>) -> Vec<Result<QueryReport, QueryError>> {
        if requests.is_empty() {
            return Vec::new();
        }
        self.lint_round(requests)
    }
}

/// Concrete SDK store factory backed by `ryo_store`.
type SdkStores<K> = WorkerStores<Stores<ColumnPoolService<K>, K, TableWorker<K>>, K>;

/// Project rows and report partials through the same worker kit.
type SdkProjector<I> = ryo_relations::form::service::FormService<
    ryo_relations::cells::service::RowEncoder<I>,
    ryo_relations::row_writer::service::RowWriterService<I>,
    I,
>;
/// Concrete project population type shared by `ScanService` and `CrossFileService`.
type SdkProjectPopulation<K> =
    ProjectPopulation<PackedTable, K, SymbolTableService, SdkProjector<K>>;

/// Concrete operator runner type wired into scan and cross-file services.
type SdkRun<K> = RunService<KernelsService<CompareService<K>, K>, StopsService<K>, K>;

/// Concrete operator preparer type wired into program loading and binding.
type SdkPrepare<K> = PrepareService<KernelsService<CompareService<K>, K>, K>;

/// Concrete cross-file service specialized for the SDK composition root.
type SdkCrossFileService<K, B, CS, M> = CrossFileService<SdkCrossFileEnv<K, B, CS, M>>;

/// Static [`LoadEnv`] binding parsing, lowering, preparation, terms, and kit `K`.
#[derive(Debug)]
struct SdkLoadEnv<K>(PhantomData<K>);

impl<K: Instruments> LoadEnv for SdkLoadEnv<K> {
    type Dictionaries = ryo_language::DictionaryFactory<K>;
    type Parse = ParseService<SharedSyntax<SyntaxService<SdkSyntaxEnv<K>>>, K>;
    type Lower = SharedLower<LowerService<SdkLowerEnv<K>>>;
    type Prepare = SdkPrepare<K>;
    type Terms = TermsService;
    type Instruments = K;
}

/// Static [`BindEnv`] binding lowering, preparation, relation catalog, and kit `K`.
#[derive(Debug)]
pub(super) struct SdkBindEnv<K>(PhantomData<K>);

impl<K: Instruments> BindEnv for SdkBindEnv<K> {
    type Dictionaries = ryo_language::DictionaryFactory<K>;
    type Lower = SharedLower<LowerService<SdkLowerEnv<K>>>;
    type Prepare = SdkPrepare<K>;
    type Catalog = CatalogService;
    type Instruments = K;
}

/// Static zero-erasure `Arc` wrapper sharing one constructed [`Screen`] service across
/// `ScreeningPassService` and `ScanService::prepare_screens`.
#[derive(Debug)]
pub(super) struct SharedScreen<T>(Arc<T>);

impl<T> Clone for SharedScreen<T> {
    fn clone(&self) -> Self {
        Self(Arc::clone(&self.0))
    }
}

impl<T: Screen> Screen for SharedScreen<T> {
    fn prepare_screens(
        &self,
        programs: &Programs,
        requirements: &ScreenRequirements,
        bound: &BoundPrograms,
        admitted: &[RuleOrdinal],
        target: ScreenTarget<'_>,
        words: &mut impl Intern,
    ) -> Screens {
        self.0
            .prepare_screens(programs, requirements, bound, admitted, target, words)
    }

    fn contents<F>(
        &self,
        screens: &Screens,
        bindings: &[BindingNumber],
        file: &F,
        scratch: &mut ScreenScratch,
        verdicts: &mut [Verdict],
    ) where
        F: ScreenFile,
    {
        self.0.contents(screens, bindings, file, scratch, verdicts);
    }

    fn checks<F>(
        &self,
        screens: &Screens,
        bindings: &[BindingNumber],
        file: &F,
        scratch: &mut ScreenScratch,
        verdicts: &mut [Verdict],
    ) where
        F: ScreenFile,
    {
        self.0.checks(screens, bindings, file, scratch, verdicts);
    }
}

/// Static [`ScreenEnv`] binding pricing, clauses, witness checks, and static catalogs.
#[derive(Debug)]
pub(super) struct SdkScreenEnv<K>(PhantomData<K>);

impl<K: Instruments> ScreenEnv for SdkScreenEnv<K> {
    type Price = PriceService<K>;
    type Clauses = ClausesService<K>;
    type WitnessRun = WitnessRunService<K>;
    type Compare = CompareService<K>;
    type Exact = ExactService<CatalogService, OperatorCatalogService<K>, K>;
    type Description = DescriptionService;
    type Instruments = K;
}

/// Static [`ScreeningPassEnv`] binding the shared screen service, symbol table, and kit `K`.
#[derive(Debug)]
pub(super) struct SdkPassEnv<K>(PhantomData<K>);

impl<K: Instruments> ScreeningPassEnv for SdkPassEnv<K> {
    type Screen = SharedScreen<ScreenService<SdkScreenEnv<K>>>;
    type Symbols = SymbolTableService;
    type Instruments = K;
}

/// Static [`ScanEnv`] binding all scan collaborators, stores, and per-worker language openers.
#[derive(Debug)]
pub(super) struct SdkScanEnv<K>(PhantomData<K>);

impl<K: Instruments> ScanEnv for SdkScanEnv<K> {
    type Dictionaries = ryo_language::DictionaryFactory<K>;
    type Trees = ryo_tree::FileTreeFactory<K>;
    type Host = RequestHosts;
    type Project = SdkProjectPopulation<K>;
    type Stores = SdkStores<K>;
    type Locate = LocateService<K>;
    type Openers = RegisteredOpeners<LanguagePortService<K>>;
    type ScreeningPass = ScreeningPassService<SdkPassEnv<K>>;
    type Run = SdkRun<K>;
    type Bind = BindService<SdkBindEnv<K>>;
    type PrepareScreens = SharedScreen<ScreenService<SdkScreenEnv<K>>>;
    type Catalog = CatalogService;
    type Terms = TermsService;
    type Operators = OperatorCatalogService<K>;
    type Symbols = SymbolTableService;
    type Instruments = K;
}

/// Static [`CrossFileEnv`] parameterized over kit `K`, rule budget `B`, closed-spread scheduler
/// `CS`, and missing-contribution resolver `M`.
#[derive(Debug)]
struct SdkCrossFileEnv<K, B, CS, M> {
    /// Measuring kit type marker.
    kit: PhantomData<K>,
    /// Rule budget type marker.
    budget: PhantomData<B>,
    /// Closed-spread scheduler type marker.
    scheduler: PhantomData<CS>,
    /// Missing-contribution resolver type marker.
    missing: PhantomData<M>,
}

impl<K, B, CS, M> CrossFileEnv for SdkCrossFileEnv<K, B, CS, M>
where
    K: Instruments,
    B: RuleBudget,
    CS: SchedulerPort,
    M: MissingContribution,
{
    type Populations = ryo_engine::ProjectPopulationFactory<
        ryo_engine::ProjectPopulationService<
            Self::Language,
            Self::Stores,
            Self::Catalog,
            Self::Description,
            Self::Symbols,
            Self::Instruments,
            Self::Projector,
            Self::Dictionaries,
        >,
    >;
    type Dictionaries = ryo_language::DictionaryFactory<K>;
    type Trees = ryo_tree::FileTreeFactory<K>;
    type Host = RequestHosts;
    type Language = SharedLanguage<LanguagePortService<K>>;
    type Stores = SdkStores<K>;
    type Catalog = CatalogService;
    type Description = DescriptionService;
    type Operators = OperatorCatalogService<K>;
    type Symbols = SymbolTableService;
    type Projector = SdkProjector<Self::Instruments>;
    type Run = SdkRun<K>;
    type Locate = LocateService<K>;
    type Spread = SchedulerCrossFileSpread<CS, K>;
    type Budget = B;
    type Missing = M;
    type Instruments = K;
}

/// Static zero-erasure `Arc` forwarding wrapper for [`CrossFile`].
#[derive(Debug)]
struct SharedCrossFile<T>(Arc<T>);

impl<T> Clone for SharedCrossFile<T> {
    fn clone(&self) -> Self {
        Self(Arc::clone(&self.0))
    }
}

impl<T: CrossFile> CrossFile for SharedCrossFile<T> {
    type Store = T::Store;
    type Host = T::Host;
    type Instruments = T::Instruments;
    type Symbols = T::Symbols;
    type Projector = T::Projector;

    fn project_population<O>(
        &self,
        programs: &Programs,
        selected: &[RuleOrdinal],
        inputs: ProjectInputs<'_, O>,
    ) -> ProjectPopulation<
        <Self::Store as PackTables>::Packed,
        Self::Instruments,
        Self::Symbols,
        Self::Projector,
    >
    where
        O: FileProject,
    {
        self.0.project_population(programs, selected, inputs)
    }

    fn handover(
        &self,
        prefix: &ryo_language::FrozenDictionary,
        absent: ryo_engine::AbsentWord,
        vocabularies: &[ryo_engine::TransferVocabulary<'_>],
    ) -> Handover<Self::Store, Self::Instruments> {
        self.0.handover(prefix, absent, vocabularies)
    }

    fn receive(&self, handover: &mut Handover<Self::Store, Self::Instruments>) {
        self.0.receive(handover);
    }

    fn cross_file<O>(
        &self,
        run: CrossFileRun<'_, Self::Host, O>,
        handed: Handovers<Self::Store, Self::Instruments>,
        retained: &mut ClosedPopulations<<Self::Store as PackTables>::Packed>,
    ) -> Result<CrossFileAnswers<Self::Store>, CrossFileError>
    where
        O: FileProject + ryo_engine::CrossFileSource,
    {
        self.0.cross_file(run, handed, retained)
    }
}

/// Static zero-erasure `Arc` forwarding wrapper for [`LanguagePort`].
#[derive(Debug)]
struct SharedLanguage<T>(Arc<T>);

impl<T> Clone for SharedLanguage<T> {
    fn clone(&self) -> Self {
        Self(Arc::clone(&self.0))
    }
}

impl<T: LanguagePort> LanguagePort for SharedLanguage<T> {
    type Instruments = T::Instruments;
    fn connections(&self) -> &[LanguageConnection<Self::Instruments>] {
        self.0.connections()
    }

    fn kind_vocabularies(&self) -> KindVocabularies {
        self.0.kind_vocabularies()
    }

    fn linked(&self) -> LinkedNames {
        self.0.linked()
    }

    fn project(
        &self,
        project: &ProjectToRead<'_>,
        symbols: &mut Symbols,
        // ignore: idiomatic.arch/no-dyn-trait - LanguagePort contract boundary
        rows: &mut dyn RowWriter,
    ) -> Result<ProjectAnswer, LanguageError> {
        self.0.project(project, symbols, rows)
    }

    fn project_entries(&self, project: &ProjectToRead<'_>) -> ProjectEntries {
        self.0.project_entries(project)
    }

    fn reads_manifest(&self, path: &FilePath) -> ManifestReading {
        self.0.reads_manifest(path)
    }

    fn unknown_reasons(&self) -> UnknownReasons {
        self.0.unknown_reasons()
    }
}

/// Static zero-erasure `Arc` forwarding wrapper for [`LoadPort`].
#[derive(Debug)]
struct SharedLoad<T>(Arc<T>);

impl<T> Clone for SharedLoad<T> {
    fn clone(&self) -> Self {
        Self(Arc::clone(&self.0))
    }
}

impl<T: LoadPort> LoadPort for SharedLoad<T> {
    fn load(&self, groups: LoadGroups<'_>) -> Vec<LoadedRules> {
        self.0.load(groups)
    }
}

/// Static zero-erasure `Arc` forwarding wrapper for [`PathGlobsPort`].
#[derive(Debug)]
struct SharedPathGlobs<T>(Arc<T>);

impl<T> Clone for SharedPathGlobs<T> {
    fn clone(&self) -> Self {
        Self(Arc::clone(&self.0))
    }
}

impl<T: PathGlobsPort> PathGlobsPort for SharedPathGlobs<T> {
    type Compiled = T::Compiled;

    fn compile(&self, globs: &[Glob]) -> Result<Self::Compiled, PathGlobsError> {
        self.0.compile(globs)
    }

    fn parse(&self, glob: &Glob) -> Result<(), PathGlobsError> {
        self.0.parse(glob)
    }

    fn select(
        &self,
        paths: &SortedPaths,
        includes: &[&Self::Compiled],
        exclude: &Self::Compiled,
        out: &mut Vec<GlobPathOrdinal>,
    ) {
        self.0.select(paths, includes, exclude, out);
    }
}

/// Static zero-erasure `Arc` forwarding wrapper for [`SessionReportPort`].
#[derive(Debug)]
struct SharedSessionReport<T>(Arc<T>);

impl<T> Clone for SharedSessionReport<T> {
    fn clone(&self) -> Self {
        Self(Arc::clone(&self.0))
    }
}

impl<T: SessionReportPort> SessionReportPort for SharedSessionReport<T> {
    fn round(&self, tally: &RoundTally) {
        self.0.round(tally);
    }
}

/// Static zero-erasure `Arc` forwarding wrapper for [`RefusalPort`].
#[derive(Debug)]
struct SharedRefusal<T>(Arc<T>);

impl<T> Clone for SharedRefusal<T> {
    fn clone(&self) -> Self {
        Self(Arc::clone(&self.0))
    }
}

impl<T: RefusalPort> RefusalPort for SharedRefusal<T> {
    fn refusal(&self, query: &RyoQlQuery, hosted: &[HostedRelation]) -> Refusal {
        self.0.refusal(query, hosted)
    }
}

/// Static `QueryEnv` over shared once-built engine services and a per-root or memory corpus.
struct SdkQueryEnv<K, B, S, CS, Co, M, Ld, Pg, C, R, Rf> {
    /// Measuring kit type marker.
    kit: PhantomData<K>,
    /// Rule budget type marker.
    budget: PhantomData<B>,
    /// Worker scheduler type marker.
    scheduler: PhantomData<S>,
    /// Closed cross-file scheduler type marker.
    closed_scheduler: PhantomData<CS>,
    /// Corpus port type marker.
    corpus: PhantomData<Co>,
    /// Missing-contribution resolver type marker.
    missing: PhantomData<M>,
    /// Rule loader port type marker.
    load: PhantomData<Ld>,
    /// Path globs port type marker.
    path_globs: PhantomData<Pg>,
    /// Cache port type marker.
    cache: PhantomData<C>,
    /// Session report sink type marker.
    report: PhantomData<R>,
    /// Refusal port type marker.
    refusal: PhantomData<Rf>,
}

impl<K, B, S, CS, Co, M, Ld, Pg, C, R, Rf> QueryEnv
    for SdkQueryEnv<K, B, S, CS, Co, M, Ld, Pg, C, R, Rf>
where
    K: Instruments,
    B: RuleBudget,
    S: SchedulerPort,
    CS: SchedulerPort,
    Co: CorpusPort,
    M: MissingContribution,
    Ld: LoadPort,
    Pg: PathGlobsPort,
    C: CachePort,
    R: SessionReportPort,
    Rf: RefusalPort,
{
    type CrossFile = SharedCrossFile<SdkCrossFileService<K, B, CS, M>>;
    type Scan = SharedScan<ScanService<SdkScanEnv<K>>>;
    type Language = SharedLanguage<LanguagePortService<K>>;
    type Load = SharedLoad<Ld>;
    type Corpus = Co;
    type PathGlobs = SharedPathGlobs<Pg>;
    type Cache = C;
    type SessionReport = SharedSessionReport<R>;
    type Refusal = SharedRefusal<Rf>;
    type Scheduler = S;
    type Instruments = K;
}

/// Static `RowsEnv` extending the shared services with a concrete [`MemoryPort`] and
/// [`SdkHeadings`].
struct SdkRowsEnv<K, B, S, CS, Co, M, Ld, Pg, C, R, Rf, Mem, H> {
    /// Measuring kit type marker.
    kit: PhantomData<K>,
    /// Rule budget type marker.
    budget: PhantomData<B>,
    /// Worker scheduler type marker.
    scheduler: PhantomData<S>,
    /// Closed cross-file scheduler type marker.
    closed_scheduler: PhantomData<CS>,
    /// Corpus port type marker.
    corpus: PhantomData<Co>,
    /// Missing-contribution resolver type marker.
    missing: PhantomData<M>,
    /// Rule loader port type marker.
    load: PhantomData<Ld>,
    /// Path globs port type marker.
    path_globs: PhantomData<Pg>,
    /// Cache port type marker.
    cache: PhantomData<C>,
    /// Session report sink type marker.
    report: PhantomData<R>,
    /// Refusal port type marker.
    refusal: PhantomData<Rf>,
    /// Host memory probe port type marker.
    memory: PhantomData<Mem>,
    /// Projection headings selected by this runner.
    headings: PhantomData<H>,
}

impl<K, B, S, CS, Co, M, Ld, Pg, C, R, Rf, Mem, H> RowsEnv
    for SdkRowsEnv<K, B, S, CS, Co, M, Ld, Pg, C, R, Rf, Mem, H>
where
    K: Instruments,
    B: RuleBudget,
    S: SchedulerPort,
    CS: SchedulerPort,
    Co: CorpusPort,
    M: MissingContribution,
    Ld: LoadPort,
    Pg: PathGlobsPort,
    C: CachePort,
    R: SessionReportPort,
    Rf: RefusalPort,
    Mem: MemoryPort,
    H: QueryHeadingsPort,
{
    type CrossFile = SharedCrossFile<SdkCrossFileService<K, B, CS, M>>;
    type Scan = SharedScan<ScanService<SdkScanEnv<K>>>;
    type Language = SharedLanguage<LanguagePortService<K>>;
    type Load = SharedLoad<Ld>;
    type Corpus = Co;
    type PathGlobs = SharedPathGlobs<Pg>;
    type Cache = C;
    type SessionReport = SharedSessionReport<R>;
    type Refusal = SharedRefusal<Rf>;
    type Scheduler = S;
    type Memory = Mem;
    type Headings = H;
    type Instruments = K;
}

/// Kernel services built once per composition and shared via `Arc` into scan, cross-file, loader,
/// validator, and headings collaborators without duplicate construction.
struct KernelServices<K: Instruments> {
    /// Shared syntax parser service.
    syntax: SharedSyntax<SyntaxService<SdkSyntaxEnv<K>>>,
    /// Comparison kernel service.
    compare: CompareService<K>,
    /// Operator catalog service.
    operators: OperatorCatalogService<K>,
    /// Kernel preparation service.
    prepare: SdkPrepare<K>,
    /// Operator graph runner service.
    run: SdkRun<K>,
    /// Shared plan lowering and typing service.
    lower: SharedLower<LowerService<SdkLowerEnv<K>>>,
    /// Shared front RyoQL check service.
    check: SharedCheck<CheckService<SdkCheckEnv<K>>>,
}

/// All constructed collaborators wired together once by [`compose`].
pub(crate) struct ComposedParts<K, B, S, CS, M, Ld, Pg, C, R, Rf>
where
    K: Instruments,
    B: RuleBudget,
    S: SchedulerPort,
    CS: SchedulerPort,
    M: MissingContribution,
{
    /// Constructed per-file scan engine.
    scan: SharedScan<ScanService<SdkScanEnv<K>>>,
    /// Constructed cross-file engine.
    cross_file: SharedCrossFile<SdkCrossFileService<K, B, CS, M>>,
    /// Linked languages port shared across query and cross-file execution.
    language: SharedLanguage<LanguagePortService<K>>,
    /// Rule-group loader port.
    load: SharedLoad<Ld>,
    /// Path glob matcher port.
    path_globs: SharedPathGlobs<Pg>,
    /// Cross-run findings cache port.
    cache: C,
    /// Session report sink port.
    session_report: SharedSessionReport<R>,
    /// Refused-query attribution port.
    refusal: SharedRefusal<Rf>,
    /// Worker scheduler port.
    scheduler: S,
    /// Measuring kit.
    kit: K,
}

impl<K, B, S, CS, M, Ld, Pg, C, R, Rf> Clone for ComposedParts<K, B, S, CS, M, Ld, Pg, C, R, Rf>
where
    K: Instruments,
    B: RuleBudget,
    S: SchedulerPort + Clone,
    CS: SchedulerPort,
    M: MissingContribution,
    C: Clone,
{
    fn clone(&self) -> Self {
        Self {
            scan: self.scan.clone(),
            cross_file: self.cross_file.clone(),
            language: self.language.clone(),
            load: self.load.clone(),
            path_globs: self.path_globs.clone(),
            cache: self.cache.clone(),
            session_report: self.session_report.clone(),
            refusal: self.refusal.clone(),
            scheduler: self.scheduler.clone(),
            kit: self.kit.clone(),
        }
    }
}

/// Supplied collaborators handed into the single [`compose`] function.
pub(crate) struct QueryRunParts<K, B, S, M, Ld, Pg, C, R, Rf>
where
    K: Instruments,
{
    /// Factories selected when registering the providers.
    workers: WorkerFactories<K>,
    /// Pre-built kernel services reused across scan, cross-file, load, and validate.
    kernels: KernelServices<K>,
    /// Shared store factory.
    stores: SdkStores<K>,
    /// Root-accurate missing-contribution resolver for cross-file collection.
    missing: M,
    /// Cross-file rule budget guard (`UnboundedBudget` for `Linter`, `ResidentBudget` for `Runner`).
    budget: B,
    /// File-scan worker scheduler.
    scheduler: S,
    /// Requested closed cross-file worker count (clamped against `connections.host_workers()`).
    closed_workers: WorkerCount,
    /// Constructed rule-group loader port.
    load: SharedLoad<Ld>,
    /// Constructed path glob matcher port.
    path_globs: SharedPathGlobs<Pg>,
    /// Constructed refused-query attribution port.
    refusal: SharedRefusal<Rf>,
    /// Shared linked-languages port.
    language: SharedLanguage<LanguagePortService<K>>,
    /// Findings cache port.
    cache: C,
    /// Session report sink port.
    session_report: R,
    /// Measuring kit.
    kit: K,
}

/// Concrete closed-spread scheduler alias returned by [`compose`].
type SdkClosedScheduler<S, K> = ClosedSpreadScheduler<S, SequentialScheduler<K>>;

/// Concrete composed parts alias returned by [`compose`].
type SdkComposed<K, B, S, M, Ld, Pg, C, R, Rf> =
    ComposedParts<K, B, S, SdkClosedScheduler<S, K>, M, Ld, Pg, C, R, Rf>;

/// Single composition function wiring the scan and cross-file services once from its supplied
/// connections and ports (shared by `Linter` and `Runner`).
pub(crate) fn compose<K, B, S, M, Ld, Pg, C, R, Rf>(
    connections: QueryRunConnections,
    parts: QueryRunParts<K, B, S, M, Ld, Pg, C, R, Rf>,
) -> SdkComposed<K, B, S, M, Ld, Pg, C, R, Rf>
where
    K: Instruments,
    B: RuleBudget,
    S: SchedulerPort + Clone,
    M: MissingContribution,
{
    let kit = parts.kit;
    let kernels = parts.kernels;
    let composer = RunComposer::new(connections, kit.clone());

    let bind = BindService::<SdkBindEnv<K>>::new(
        kernels.lower,
        kernels.prepare,
        CatalogService,
        parts.workers.dictionaries.clone(),
        kit.clone(),
    );
    let screen = SharedScreen(Arc::new(ScreenService::<SdkScreenEnv<K>>::new(
        ScreenParts {
            price: PriceService::new(kit.clone()),
            clauses: ClausesService::new(kit.clone()),
            witness_run: WitnessRunService::new(kit.clone()),
            compare: kernels.compare,
            exact: ExactService::new(CatalogService, kernels.operators.clone(), kit.clone()),
            description: DescriptionService,
            instruments: kit.clone(),
        },
    )));
    let pass =
        ScreeningPassService::<SdkPassEnv<K>>::new(screen.clone(), SymbolTableService, kit.clone());
    let locate = LocateService::new(kit.clone());
    let openers = RegisteredOpeners::from_shared(Arc::clone(&parts.language.0));
    let scan = SharedScan(Arc::new(ScanService::<SdkScanEnv<K>>::new(ScanParts {
        pass,
        run: kernels.run.clone(),
        stores: parts.stores.clone(),
        bind,
        prepare_screens: screen,
        locate: locate.clone(),
        catalog: CatalogService,
        terms: TermsService,
        operators: kernels.operators.clone(),
        symbols: SymbolTableService,
        openers,
        dictionaries: parts.workers.dictionaries.clone(),
        trees: parts.workers.trees.clone(),
        instruments: kit.clone(),
    })));
    let closed_scheduler = composer.select_closed_scheduler(parts.closed_workers, &parts.scheduler);
    let cross_file = SharedCrossFile(Arc::new(
        CrossFileService::<SdkCrossFileEnv<K, B, _, M>>::new(CrossFileParts {
            populations: ryo_engine::ProjectPopulationFactory::default(),
            language: parts.language.clone(),
            stores: parts.stores,
            catalog: CatalogService,
            description: DescriptionService,
            operators: kernels.operators,
            symbols: SymbolTableService,
            run: kernels.run,
            locate,
            spread: SchedulerCrossFileSpread::new(closed_scheduler, kit.clone()),
            budget: parts.budget,
            missing: parts.missing,
            projector: ryo_relations::form::service::FormService::new(
                ryo_relations::cells::service::RowEncoder::new(kit.clone()),
                ryo_relations::row_writer::service::RowWriterService::new(kit.clone()),
                kit.clone(),
            ),
            dictionaries: parts.workers.dictionaries.clone(),
            trees: parts.workers.trees.clone(),
            instruments: kit.clone(),
        }),
    ));
    ComposedParts {
        scan,
        cross_file,
        language: parts.language,
        load: parts.load,
        path_globs: parts.path_globs,
        cache: parts.cache,
        session_report: SharedSessionReport(Arc::new(parts.session_report)),
        refusal: parts.refusal,
        scheduler: parts.scheduler,
        kit,
    }
}

/// Collects static skipped directory names across all registered languages.
fn language_skips_of(languages: &Languages<impl Instruments>) -> Arc<[FilePath]> {
    languages
        .skipped()
        .into_keys()
        .map(|directory| FilePath::from(String::from(<&str>::from(directory))))
        .collect()
}

/// Shared load, refusal, and path-glob ports built once per `Linter` or `Runner`.
struct SharedRunPorts<L, R, P> {
    /// Shared query program loader port.
    load: SharedLoad<L>,
    /// Shared query refusal port.
    refusal: SharedRefusal<R>,
    /// Shared path glob matching port.
    path_globs: SharedPathGlobs<P>,
}

/// Composed edge builder holding opened connections and the active instrumentation kit once for
/// both `Linter` and `Runner` construction.
struct RunComposer<K: Instruments> {
    /// Opened host-parallelism connections for `query run`.
    connections: QueryRunConnections,
    /// Measuring kit injected into every wired service and adapter.
    kit: K,
}

impl<K: Instruments> RunComposer<K> {
    /// Creates a composer bound to `connections` and `kit`.
    const fn new(connections: QueryRunConnections, kit: K) -> Self {
        Self { connections, kit }
    }

    /// Selects the closed cross-file scheduler from `self.connections.host_workers()` and
    /// `closed_workers`.
    fn select_closed_scheduler<S>(
        &self,
        closed_workers: WorkerCount,
        scheduler: &S,
    ) -> SdkClosedScheduler<S, K>
    where
        S: SchedulerPort + Clone,
    {
        let host_cap = u32::from(self.connections.host_workers()).max(1_u32);
        let effective_closed = u32::from(closed_workers).min(host_cap);
        if effective_closed <= 1_u32 {
            ClosedSpreadScheduler::Single(SequentialScheduler::new(self.kit.clone()))
        } else {
            ClosedSpreadScheduler::Pooled(scheduler.clone())
        }
    }

    /// Builds every kernel service once for `self.kit`.
    fn build_kernel_services(&self) -> KernelServices<K> {
        let syntax = SharedSyntax(Arc::new(SyntaxService::<SdkSyntaxEnv<K>>::new(
            ryo_ryoql::ProgramTextService::new(
                ryo_ryoql::ProgramLineService::new(
                    ryo_ryoql::QuerySyntaxService::new(
                        ryo_ryoql::QueryTokensService::new(self.kit.clone()),
                        self.kit.clone(),
                    ),
                    ryo_ryoql::QueryTokensService::new(self.kit.clone()),
                    self.kit.clone(),
                ),
                ryo_ryoql::ProgramIdentityService::new(self.kit.clone()),
                self.kit.clone(),
            ),
            self.kit.clone(),
        )));
        let operator_items = ryo_operators::OperatorItems::all();
        let function_items = ryo_operators::FunctionItems::all();
        let compare = CompareService::new(function_items.clone(), self.kit.clone());
        let operators = OperatorCatalogService::new(operator_items, self.kit.clone());
        let kernels = KernelsService::new(&operators, compare.clone(), self.kit.clone());
        let stops = StopsService::new(function_items, self.kit.clone());
        let run = RunService::new(kernels.clone(), stops, self.kit.clone());
        let prepare = PrepareService::new(kernels, self.kit.clone());
        let lower = SharedLower(Arc::new(LowerService::<SdkLowerEnv<K>>::new(LowerParts {
            catalog: CatalogService,
            operators: operators.clone(),
            expand: expansion(operators.clone(), self.kit.clone()),
            kind_check: ryo_plan::KindCheckService::new(
                CatalogService,
                compare.clone(),
                self.kit.clone(),
            ),
            typing: ryo_plan::TypingService::new(
                CatalogReader::new(CatalogService, self.kit.clone()),
                DescriptionReader::new(DescriptionService, self.kit.clone()),
                VocabularyReader::new(self.kit.clone()),
                self.kit.clone(),
            ),
            passes: PassesService::new(self.kit.clone()),
            partition: PartitionService::new(self.kit.clone()),
            instruments: self.kit.clone(),
        })));
        let check = SharedCheck(Arc::new(CheckService::<SdkCheckEnv<K>>::new(
            syntax.clone(),
            CatalogService,
            operators.clone(),
            ryo_ryoql::ConditionSitesService::new(self.kit.clone()),
            ryo_ryoql::ObservationInputsService::new(self.kit.clone()),
            ryo_ryoql::ValidationService::new(CatalogService, operators.clone(), self.kit.clone()),
            self.kit.clone(),
        )));
        KernelServices {
            syntax,
            compare,
            operators,
            prepare,
            run,
            lower,
            check,
        }
    }

    /// Constructs the shared load, refusal, and path-glob ports once from `kernels` and `language`.
    fn build_shared_ports(
        &self,
        kernels: &KernelServices<K>,
        language: &SharedLanguage<LanguagePortService<K>>,
        pack_cache: PackCachePolicy,
        workers: &WorkerFactories<K>,
    ) -> SharedRunPorts<
        impl LoadPort + use<K>,
        impl RefusalPort + use<K>,
        impl PathGlobsPort + use<K>,
    > {
        let parse = ParseService::new(kernels.syntax.clone(), self.kit.clone());
        let loader = LoadService::<SdkLoadEnv<K>>::new(
            parse,
            kernels.lower.clone(),
            kernels.prepare.clone(),
            TermsService,
            workers.dictionaries.clone(),
            self.kit.clone(),
        );
        let load = SharedLoad(Arc::new(
            ryo_query::outbound::load::factory::programs_with_blake3_cache(
                loader,
                CatalogService,
                pack_cache,
                self.kit.clone(),
            ),
        ));
        let validator = ryo_validate::inbound::use_cases::validate::use_case::ValidateUseCaseImpl::<
            ryo_validate::inbound::use_cases::validate::use_case::ValidatePorts<_, _, _, K>,
        >::new(
            ryo_validate::outbound::check::factory::ryoql(kernels.check.clone(), self.kit.clone()),
            ryo_validate::outbound::judge::factory::plan(kernels.lower.clone(), self.kit.clone()),
            ValidationLanguagesService::new(language.clone(), self.kit.clone()),
            self.kit.clone(),
        );
        let refusal = SharedRefusal(Arc::new(SdkRefusal::new(validator)));
        let path_globs = SharedPathGlobs(Arc::new(
            ryo_query::outbound::path_globs::factory::globset(self.kit.clone()),
        ));
        SharedRunPorts {
            load,
            refusal,
            path_globs,
        }
    }

    /// Builds a `QueryUseCaseImpl` from already-composed shared parts and a concrete `corpus`.
    fn instantiate_query_use_case<B, S, CS, Co, M, Ld, Pg, C, R, Rf>(
        &self,
        parts: &ComposedParts<K, B, S, CS, M, Ld, Pg, C, R, Rf>,
        corpus: Co,
    ) -> impl QueryUseCase + use<K, B, S, CS, Co, M, Ld, Pg, C, R, Rf>
    where
        B: RuleBudget,
        S: SchedulerPort + Clone,
        CS: SchedulerPort,
        Co: CorpusPort,
        M: MissingContribution,
        Ld: LoadPort,
        Pg: PathGlobsPort,
        C: CachePort + Clone,
        R: SessionReportPort,
        Rf: RefusalPort,
    {
        ryo_query::inbound::use_cases::query::use_case::QueryUseCaseImpl::<
            SdkQueryEnv<K, B, S, CS, Co, M, Ld, Pg, C, R, Rf>,
        >::new(
            QueryPorts {
                scan: parts.scan.clone(),
                cross_file: parts.cross_file.clone(),
                language: parts.language.clone(),
                load: parts.load.clone(),
                corpus,
                path_globs: parts.path_globs.clone(),
                cache: parts.cache.clone(),
                session_report: parts.session_report.clone(),
                refusal: parts.refusal.clone(),
                scheduler: parts.scheduler.clone(),
            },
            self.kit.clone(),
        )
    }

    /// Builds a full production [`Linter`] once, emitting `sdk.linter.new` around composition.
    fn build_linter<C, R, S>(
        self,
        languages: LanguageRegistrations<K>,
        pool: WorkerPool<S>,
        cache: C,
        report: R,
    ) -> Linter
    where
        C: KeptRun + 'static,
        R: SessionReportPort + 'static,
        S: SchedulerPort + 'static,
    {
        let start = self.kit.enter(PointName::from(SdkRunPoint::LinterNew));
        let workers = languages.workers;
        let linked = Languages(languages.connections);
        let language_skips = language_skips_of(&linked);
        let shared_cache = SharedKeptRun::new(cache);
        let disk_factory = SdkDiskCorpusFactory {
            language_skips,
            cache: shared_cache.clone(),
            kit: self.kit.clone(),
            open_corpus: |root: RootPath, skipped: SkippedDirectories, kit: K| {
                ryo_query::outbound::corpus::factory::ignore(root, Vec::new(), skipped, kit)
            },
            corpus: PhantomData,
        };
        let missing = SdkMissingContribution::new(disk_factory.clone());
        let closed_workers = shared_cache.closed_workers(pool.workers());
        let scheduler = pool.bind(self.kit.clone());
        let stores = worker_stores(self.kit.clone());
        let kernels = self.build_kernel_services();
        let language = SharedLanguage(Arc::new(LanguagePortService::new(linked, self.kit.clone())));
        let SharedRunPorts {
            load,
            refusal,
            path_globs,
        } = self.build_shared_ports(&kernels, &language, shared_cache.pack_cache(), &workers);

        let parts = compose(
            self.connections,
            QueryRunParts {
                workers,
                kernels,
                stores,
                missing,
                budget: UnboundedBudget::new(self.kit.clone()),
                scheduler,
                closed_workers,
                load,
                path_globs,
                refusal,
                language,
                cache: shared_cache.clone(),
                session_report: report,
                kit: self.kit.clone(),
            },
        );

        let given_corpus = ryo_query::outbound::corpus::factory::memory(
            Vec::new(),
            GivenProjectInventory::default(),
            self.kit.clone(),
        );
        let given_use_case = self.instantiate_query_use_case(&parts, given_corpus);
        let kit = self.kit;
        let root_kit = kit.clone();
        let connections = self.connections;
        let rooted = RootedQuery::new(
            given_use_case,
            move |root: RootPath| {
                let corpus = RoundDiskCorpus::new(root, disk_factory.clone());
                let root_composer = RunComposer::new(connections, root_kit.clone());
                let use_case = root_composer.instantiate_query_use_case(&parts, corpus.clone());
                RootEntry { use_case, corpus }
            },
            shared_cache,
        );
        kit.leave(start, &[]);
        let measured = Measured { inner: rooted, kit };
        Linter {
            inner: Box::new(measured),
        }
    }

    /// Builds a composed [`Runner`] over an injected [`MemoryPort`] so services are wired once and
    /// `memory.budget()` is probed exactly once per [`Runner::run`] invocation.
    fn build_runner_with_memory<S, M>(
        self,
        languages: LanguageRegistrations<K>,
        pool: WorkerPool<S>,
        memory_port: M,
    ) -> Runner
    where
        S: SchedulerPort + 'static,
        M: MemoryPort + 'static,
    {
        let workers = languages.workers;
        let linked = Languages(languages.connections);
        let language_skips = language_skips_of(&linked);
        let cache = SharedKeptRun::new(InProcessStore::new(
            ryo_query::outbound::cache::factory::discard(self.kit.clone()),
        ));
        let disk_factory = SdkDiskCorpusFactory {
            language_skips,
            cache: cache.clone(),
            kit: self.kit.clone(),
            open_corpus: |root: RootPath, skipped: SkippedDirectories, kit: K| {
                ryo_query::outbound::corpus::factory::ignore(root, Vec::new(), skipped, kit)
            },
            corpus: PhantomData,
        };
        let missing = SdkMissingContribution::new(disk_factory.clone());
        let kernels = self.build_kernel_services();
        let headings = collect_named_declarations(&linked.0)
            .map(|named| SdkHeadings::new(kernels.check.clone(), kernels.lower.clone(), named));
        let language = SharedLanguage(Arc::new(LanguagePortService::new(linked, self.kit.clone())));
        let SharedRunPorts {
            load,
            refusal,
            path_globs,
        } = self.build_shared_ports(&kernels, &language, PackCachePolicy::Disabled, &workers);
        let closed_workers = pool.workers();
        let scheduler = pool.bind(self.kit.clone());
        let closed_scheduler = self.select_closed_scheduler(closed_workers, &scheduler);
        let stores = worker_stores(self.kit.clone());

        let bind = BindService::<SdkBindEnv<K>>::new(
            kernels.lower,
            kernels.prepare,
            CatalogService,
            workers.dictionaries.clone(),
            self.kit.clone(),
        );
        let screen = SharedScreen(Arc::new(ScreenService::<SdkScreenEnv<K>>::new(
            ScreenParts {
                price: PriceService::new(self.kit.clone()),
                clauses: ClausesService::new(self.kit.clone()),
                witness_run: WitnessRunService::new(self.kit.clone()),
                compare: kernels.compare,
                exact: ExactService::new(
                    CatalogService,
                    kernels.operators.clone(),
                    self.kit.clone(),
                ),
                description: DescriptionService,
                instruments: self.kit.clone(),
            },
        )));
        let pass = ScreeningPassService::<SdkPassEnv<K>>::new(
            screen.clone(),
            SymbolTableService,
            self.kit.clone(),
        );
        let locate = LocateService::new(self.kit.clone());
        let openers = RegisteredOpeners::from_shared(Arc::clone(&language.0));
        let scan = SharedScan(Arc::new(ScanService::<SdkScanEnv<K>>::new(ScanParts {
            pass,
            run: kernels.run.clone(),
            stores: stores.clone(),
            bind,
            prepare_screens: screen,
            locate: locate.clone(),
            catalog: CatalogService,
            terms: TermsService,
            operators: kernels.operators.clone(),
            symbols: SymbolTableService,
            openers,
            dictionaries: workers.dictionaries.clone(),
            trees: workers.trees.clone(),
            instruments: self.kit.clone(),
        })));
        let session_report = SharedSessionReport(Arc::new(
            ryo_query::outbound::session_report::factory::off(self.kit.clone()),
        ));

        Runner {
            inner: Box::new(ComposedRunner {
                scan,
                language,
                load,
                path_globs,
                cache,
                session_report,
                refusal,
                scheduler,
                closed_scheduler,
                stores,
                operators: kernels.operators,
                run: kernels.run,
                locate,
                disk_factory,
                missing,
                headings,
                memory_port: SharedMemory::new(memory_port),
                workers,
                kit: self.kit,
            }),
        }
    }
}

/// Composed tabular query executor held inside [`Runner`], reusing all once-built services across
/// repeated `run` invocations while probing the injected memory port once per call.
struct ComposedRunner<K, S, M, D, F, Ld, Pg, C, R, Rf, H>
where
    K: Instruments,
    S: SchedulerPort + Clone,
    M: MemoryPort,
    D: DiskCorpusFactory,
    F: MissingContribution,
{
    /// Shared per-file scan engine.
    scan: SharedScan<ScanService<SdkScanEnv<K>>>,
    /// Shared linked languages port.
    language: SharedLanguage<LanguagePortService<K>>,
    /// Shared rule-group loader port.
    load: SharedLoad<Ld>,
    /// Shared path glob matcher port.
    path_globs: SharedPathGlobs<Pg>,
    /// Shared discard findings cache.
    cache: C,
    /// Shared silent session report sink.
    session_report: SharedSessionReport<R>,
    /// Shared refused-query attribution port.
    refusal: SharedRefusal<Rf>,
    /// File-scan worker scheduler.
    scheduler: S,
    /// Closed cross-file worker scheduler.
    closed_scheduler: SdkClosedScheduler<S, K>,
    /// Shared store factory.
    stores: SdkStores<K>,
    /// Shared operator catalog.
    operators: OperatorCatalogService<K>,
    /// Shared operator runner.
    run: SdkRun<K>,
    /// Shared tree locator.
    locate: LocateService<K>,
    /// Disk corpus factory for per-call roots.
    disk_factory: D,
    /// Missing-contribution resolver for cross-file collection.
    missing: F,
    /// Pre-built headings resolver or named-declaration conflict message.
    headings: Result<H, Message>,
    /// Shared memory port probed once per `run` call.
    memory_port: SharedMemory<M>,
    /// Registration factories retained for per-run cross-file execution.
    workers: WorkerFactories<K>,
    /// Active measuring kit.
    kit: K,
}

impl<K, S, M, D, F, Ld, Pg, C, R, Rf, H> RunExecutor
    for ComposedRunner<K, S, M, D, F, Ld, Pg, C, R, Rf, H>
where
    K: Instruments,
    S: SchedulerPort + Clone + 'static,
    M: MemoryPort + 'static,
    D: DiskCorpusFactory + Clone + 'static,
    F: MissingContribution + Clone + 'static,
    Ld: LoadPort + 'static,
    Pg: PathGlobsPort + 'static,
    C: CachePort + Clone + 'static,
    R: SessionReportPort + 'static,
    Rf: RefusalPort + 'static,
    H: QueryHeadingsPort + Clone + 'static,
{
    fn run(&self, request: RunRequest) -> Result<RunReport, RowsError> {
        if request.root.to_str().is_none() {
            return Err(RowsError::PathNotText { path: request.root });
        }
        let headings = self
            .headings
            .clone()
            .map_err(|reason| RowsError::Query { reason })?;
        let captured_budget = self.memory_port.budget().map_err(|err| RowsError::Io {
            what: Port::Memory,
            reason: ReadFailure::from(err.to_string()),
        })?;
        let resident_budget =
            ResidentBudget::new(self.memory_port.clone(), captured_budget, self.kit.clone());
        let fixed_memory = FixedBudgetMemory::new(self.memory_port.clone(), captured_budget);

        let root_key = canonical_root_key(&request.root)
            .unwrap_or_else(|| RootPath::from(request.root.to_string_lossy().into_owned()));
        let corpus = RoundDiskCorpus::new(root_key, self.disk_factory.clone());

        let cross_file = SharedCrossFile(Arc::new(CrossFileService::<
            SdkCrossFileEnv<K, ResidentBudget<SharedMemory<M>, K>, SdkClosedScheduler<S, K>, F>,
        >::new(CrossFileParts {
            populations: ryo_engine::ProjectPopulationFactory::default(),
            language: self.language.clone(),
            stores: self.stores.clone(),
            catalog: CatalogService,
            description: DescriptionService,
            operators: self.operators.clone(),
            symbols: SymbolTableService,
            run: self.run.clone(),
            locate: self.locate.clone(),
            spread: SchedulerCrossFileSpread::new(self.closed_scheduler.clone(), self.kit.clone()),
            budget: resident_budget,
            missing: self.missing.clone(),
            projector: ryo_relations::form::service::FormService::new(
                ryo_relations::cells::service::RowEncoder::new(self.kit.clone()),
                ryo_relations::row_writer::service::RowWriterService::new(self.kit.clone()),
                self.kit.clone(),
            ),
            dictionaries: self.workers.dictionaries.clone(),
            trees: self.workers.trees.clone(),
            instruments: self.kit.clone(),
        })));

        let rows = ryo_query::inbound::use_cases::rows::use_case::RowsUseCaseImpl::<
            SdkRowsEnv<_, _, _, _, _, _, _, _, _, _, _, _, _>,
        >::new(
            RowsPorts {
                scan: self.scan.clone(),
                cross_file,
                language: self.language.clone(),
                load: self.load.clone(),
                corpus,
                path_globs: self.path_globs.clone(),
                cache: self.cache.clone(),
                session_report: self.session_report.clone(),
                refusal: self.refusal.clone(),
                scheduler: self.scheduler.clone(),
                memory: fixed_memory,
                headings,
            },
            self.kit.clone(),
        );
        rows.rows(request)
    }
}

/// Builds a full production [`Linter`] using silent instrumentation (`InstrumentsOff`) and the
/// silent session report sink.
pub(super) fn build_silent_linter<C, S>(
    connections: QueryRunConnections,
    languages: LanguageRegistrations<InstrumentsOff>,
    pool: WorkerPool<S>,
    cache: C,
) -> Linter
where
    C: KeptRun + 'static,
    S: SchedulerPort + 'static,
{
    build_linter(
        connections,
        languages,
        pool,
        cache,
        ryo_query::outbound::session_report::factory::off(InstrumentsOff),
    )
}

/// Builds a full production [`Linter`] once, emitting `sdk.linter.new` around composition.
pub(super) fn build_linter<C, K, R, S>(
    connections: QueryRunConnections,
    languages: LanguageRegistrations<K>,
    pool: WorkerPool<S>,
    cache: C,
    report: R,
) -> Linter
where
    C: KeptRun + 'static,
    K: Instruments,
    R: SessionReportPort + 'static,
    S: SchedulerPort + 'static,
{
    RunComposer::new(connections, languages.kit.clone())
        .build_linter(languages, pool, cache, report)
}

/// Builds a full production [`Runner`] once with silent instrumentation (`InstrumentsOff`).
pub(super) fn build_silent_runner<S>(
    connections: QueryRunConnections,
    languages: LanguageRegistrations<InstrumentsOff>,
    pool: WorkerPool<S>,
    memory: MemoryBudget,
) -> Runner
where
    S: SchedulerPort + 'static,
{
    let memory_port = ryo_query::outbound::memory::factory::sysinfo(memory, InstrumentsOff);
    RunComposer::new(connections, languages.kit).build_runner_with_memory(
        languages,
        pool,
        memory_port,
    )
}

/// Builds a full production [`Runner`] over the host `sysinfo` memory probe instrumented with
/// `kit`.
pub(super) fn build_runner<K, S>(
    connections: QueryRunConnections,
    languages: LanguageRegistrations<K>,
    pool: WorkerPool<S>,
    memory: MemoryBudget,
) -> Runner
where
    K: Instruments,
    S: SchedulerPort + 'static,
{
    let memory_port = ryo_query::outbound::memory::factory::sysinfo(memory, languages.kit.clone());
    build_runner_with_memory(connections, languages, pool, memory_port)
}

/// Builds a [`Runner`] over an injected [`MemoryPort`] so tests can verify single-probe and
/// failure-propagation behavior without touching the host OS probe.
pub(super) fn build_runner_with_memory<K, S, M>(
    connections: QueryRunConnections,
    languages: LanguageRegistrations<K>,
    pool: WorkerPool<S>,
    memory_port: M,
) -> Runner
where
    K: Instruments,
    S: SchedulerPort + 'static,
    M: MemoryPort + 'static,
{
    RunComposer::new(connections, languages.kit.clone()).build_runner_with_memory(
        languages,
        pool,
        memory_port,
    )
}

impl<K: Instruments> ryo_ryoql::SyntaxEnv for SdkSyntaxEnv<K> {
    type Documents = ryo_ryoql::ProgramTextService<
        ryo_ryoql::ProgramLineService<
            ryo_ryoql::QuerySyntaxService<
                ryo_ryoql::QueryTokensService<Self::Instruments>,
                Self::Instruments,
            >,
            ryo_ryoql::QueryTokensService<Self::Instruments>,
            Self::Instruments,
        >,
        ryo_ryoql::ProgramIdentityService<Self::Instruments>,
        Self::Instruments,
    >;
    type Instruments = K;
}

/// Bind the worker lifecycle and table pool to the same run.
fn worker_stores<I>(kit: I) -> SdkStores<I>
where
    I: Instruments,
{
    WorkerStores::new(
        Stores::new(
            ColumnPoolService::new(kit.clone()),
            kit.clone(),
            TableWorker { kit: kit.clone() },
        ),
        kit,
    )
}

/// Population implementation used by this adapter.
type Pieces<I> = PopulationService<I, RoomService<I>, IndexService<I>>;
/// Shared services of one worker.
type Worker<P, I> =
    TableService<P, I, RoomService<I>, IndexService<I>, ColumnService<I>, Pieces<I>>;
/// A worker store bound to the selected column pool and recorder.
type Store<P, I> = StoreService<
    Worker<P, I>,
    I,
    DistinctService<Worker<P, I>, I>,
    WriterService<Worker<P, I>, I>,
    PackService<I, RoomService<I>, Pieces<I>>,
    ShapeService<I>,
    AnswerService<I>,
    ReceiveService<I>,
>;

/// Bind one worker's services with the recorder chosen by the run.
#[derive(Clone, Debug)]
pub(crate) struct TableWorker<I> {
    /// Shared instrumentation for worker-local services.
    kit: I,
}
impl<P: ColumnPool, I: Instruments> WorkerBuilder<P> for TableWorker<I> {
    type Store = Store<P, I>;
    fn build(&self, worker: WorkerLease<P>) -> Self::Store {
        let instruments = self.kit.clone();
        let WorkerLease { pool, share } = worker;
        let room = Rc::new(WorkerRoom::default());
        let rooms = Rc::new(RoomService::new(Rc::clone(&room), instruments.clone()));
        let indexes = Rc::new(IndexService::new(Rc::clone(&room), instruments.clone()));
        let population = Rc::new(PopulationService::new(
            Rc::clone(&rooms),
            Rc::clone(&indexes),
            instruments.clone(),
        ));
        let context = Rc::new(TableService::new(
            pool,
            instruments.clone(),
            Rc::clone(&rooms),
            indexes,
            ColumnService::new(instruments.clone()),
            Rc::clone(&population),
        ));
        let parts = StoreParts {
            distinct: DistinctService::new(
                Rc::clone(&context),
                ryo_table::row_key::service::RowGrouping::new(instruments.clone()),
                instruments.clone(),
            ),
            writers: WriterService::new(Rc::clone(&context), instruments.clone()),
            packs: PackService::new(
                rooms,
                population,
                ryo_table::table::service::WordTranslator::new(instruments.clone()),
                WordEncoder::new(instruments.clone()),
                instruments.clone(),
            ),
            shapes: ShapeService::new(instruments.clone()),
            answers: AnswerService::new(instruments.clone()),
            receiver: ReceiveService::new(room, instruments.clone()),
            context,
            share,
        };
        StoreService::new(parts, instruments)
    }
}
