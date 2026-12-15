// ignore: idiomatic.arch/file-length - single SDK composition root uniting Linter and Runner zero-erasure static wiring

//! Single production composition root wiring `Linter::new`, `Linter::instrumented`,
//! `Runner::new`, and `Runner::instrumented` with once-built shared services and zero-erasure
//! static wiring.

use super::super::types::LanguageRegistrations;
use super::connections::{
    DefaultScheduler, QueryRunConnections, SequentialScheduler, canonical_root_key,
};
use super::constants::{COUNT_ROWS_IN, COUNT_ROWS_OUT, POINT_LINTER_LINT, POINT_LINTER_NEW};
use super::corpus::{
    DiskCorpusFactory, RootEntry, RootedQuery, RoundDiskCorpus, SdkDiskCorpusFactory,
    SdkMissingContribution,
};
use super::headings::{
    FixedBudgetMemory, SdkHeadings, SdkRefusal, SharedMemory, collect_named_declarations,
};
use super::interface::{LintEntryServicePort, RunEntryServicePort};
use super::openers::{RegisteredOpeners, SharedScan};
use super::pool::PoolScheduler;
use super::types::{Linter, Runner, WorkerPool};
use crate::domain::cache::types::{InProcessStore, KeptRun, SharedKeptRun};
use crate::domain::capacity::types::ClosedSpreadScheduler;
use crate::domain::language::types::WorkerFactories;
use crate::domain::wiring::types::{SdkSyntaxEnv, SharedCheck, SharedLower, SharedSyntax};
use core::marker::PhantomData;
use instrumentation::{
    CountAmount, CountName, Instruments, MeasurementCount, Off as InstrumentsOff, PointName,
    count_literal, point_literal,
};
use ryo_engine::cross_file::interface::RuleBudgetServicePort;
use ryo_engine::{
    ClausesService, ClosedPopulations, CrossFile, CrossFileAnswers, CrossFileEnv, CrossFileError,
    CrossFileParts, CrossFileRun, CrossFileService, ExactService, Handover, Handovers,
    MissingContribution, PriceService, ProjectInputs, ProjectPopulation, ScanEnv, ScanParts,
    ScanService, Screen, ScreenEnv, ScreenFile, ScreenParts, ScreenRequirements, ScreenScratch,
    ScreenService, ScreenTarget, ScreeningPassEnv, ScreeningPassService, Screens, Verdict,
    WitnessRunService,
};
use ryo_language::{
    Dictionary, FilePath, FileProject, GivenProjectInventory, LanguageConnection, LanguageError,
    LanguagePort, LanguagePortService, Languages, LinkedNames, ManifestReading, ProjectAnswer,
    ProjectEntries, ProjectToRead, RootPath, SymbolTableService, Symbols, UnknownReasons,
};
use ryo_operators::{
    CompareService, KernelsService, OperatorCatalogService, PrepareService, RuleOrdinal,
    RunService, StopsService,
};
use ryo_operators::{
    prefix::interface::PrefixServicePort, worker::interface::WorkerServicePort as _,
};
use ryo_plan::lower::types::LowerParts;
use ryo_plan::partition::service::PartitionService;
use ryo_plan::passes::service::PassesService;
use ryo_plan::{lower::interface::LowerServicePort, lower::types::BindingNumber};
use ryo_programs::bind::interface::BindServicePort;
use ryo_programs::selection::interface::SelectionServicePort as _;
use ryo_programs::{BoundPrograms, LoadedRules, Programs};
use ryo_query::inbound::use_cases::query::interface::QueryFactoryServicePort as _;
use ryo_query::inbound::use_cases::query::interface::QueryUseCase;
use ryo_query::inbound::use_cases::query::types::PipelineEnv;
use ryo_query::inbound::use_cases::query::types::PipelineParts;
use ryo_query::inbound::use_cases::rows::interface::RowsUseCase as _;
use ryo_query::inbound::use_cases::rows::types::RowsEnv;
use ryo_query::inbound::use_cases::rows::types::RowsPorts;
use ryo_query::outbound::load::types::{LoadGroups, PackCachePolicy};
use ryo_query::outbound::path_globs::types::{Glob, GlobPathOrdinal, SortedPaths};
use ryo_query::outbound::scheduler::types::{JobCount, JobNumber, Spread};
use ryo_query::{
    CacheOutboundPort, CorpusOutboundPort, LoadOutboundPort, MemoryBudget, MemoryOutboundPort,
    Message, PathGlobsError, PathGlobsOutboundPort, Port, QueryError, QueryReport, QueryRequest,
    ReadFailure, Refusal, RefusalOutboundPort, RequestHosts, RoundTally, RowsError, RunReport,
    RunRequest, SchedulerError, SchedulerOutboundPort, SessionReportOutboundPort,
    SkippedDirectories, WorkerCount,
};
use ryo_relations::{
    CatalogService, DescriptionService, TermsService,
    description::types::{HostedRelation, KindVocabularies},
};
use ryo_ryoql::{CheckEnv, CheckService, RyoQlQuery, RyoQlSyntaxService};
use ryo_table::pack_tables::interface::PackTablesServicePort as PackTables;
use ryo_table::row_lookup::types::IndexSpare;
use ryo_table::table::interface::TableServicePort;
use ryo_table::tables::interface::TablesServicePort;
use ryo_tree::trees::interface::TreesServicePort;
use std::sync::Arc;

impl<I: Instruments> SchedulerOutboundPort for DefaultScheduler<I> {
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

impl<I: Instruments> SchedulerOutboundPort for SequentialScheduler<I> {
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

/// Measuring wrapper implementing [`LintEntryServicePort`] for `Linter`: skips empty batches immediately
/// and records `sdk.linter.lint` with `rows_in` and `rows_out` counts for every non-empty round.
#[derive(Debug)]
pub(super) struct LintEntryService<U, K> {
    /// Inner query use case receiving each non-empty round once.
    pub(super) inner: U,
    /// Measuring kit injected at `Linter::new` or `Linter::instrumented`.
    pub(super) kit: K,
}

impl<U: QueryUseCase, K: Instruments> LintEntryServicePort for LintEntryService<U, K> {
    fn lint(&self, requests: Vec<QueryRequest>) -> Vec<Result<QueryReport, QueryError>> {
        if requests.is_empty() {
            return Vec::new();
        }
        self.lint_round(requests)
    }
}

impl<K: Instruments> LanguageRegistrations<K> {
    /// Select the recorder for provider registration, validation, and all query workers.
    #[must_use = "register providers and pass this bundle to an SDK entry"]
    pub fn instrumented(
        kit: K,
    ) -> LanguageRegistrations<
        K,
        impl ryo_language::Dictionaries<Instruments = K>,
        impl TreesServicePort,
    > {
        let table = ryo_table::factory::new(kit.clone(), IndexSpare::default());
        LanguageRegistrations {
            workers: WorkerFactories {
                dictionaries: ryo_symbols::factory::new(kit.clone()),
                trees: ryo_tree::factory::new(kit.clone(), table.row_lookup()),
            },
            kit,
            connections: Vec::new(),
        }
    }
}

/// Select the column pool and independent indexing workers for a single run.
fn build_stores(
    kit: impl Instruments,
    table: impl TableServicePort + 'static,
) -> impl TablesServicePort + Clone + Send + 'static {
    ryo_store::factory::new(
        ryo_column_pool::factory::new(kit.clone()),
        table.clone().row_key(),
        table.clone().row_lookup(),
        table,
        kit,
    )
}

/// Project rows and report partials through the same worker kit.
type SdkProjector<I> = ryo_relations::form::service::FormService<
    ryo_relations::cells::service::RowEncoder<I>,
    ryo_relations::row_writer::service::RowWriterService<I>,
    I,
>;
/// Concrete project population type shared by `ScanService` and `CrossFileService`.
type SdkProjectPopulation<K, Words, Stores> =
    ProjectPopulation<Stores, K, SymbolTableService, SdkProjector<K>, Words>;

/// Concrete operator runner type wired into scan and cross-file services.
type SdkRun<K, Words, Prefix> =
    RunService<KernelsService<CompareService<K>, K, Words>, StopsService<K, Prefix>, K>;

/// Concrete operator preparer type wired into program loading and binding.
type SdkPrepare<K, Words> = PrepareService<KernelsService<CompareService<K>, K, Words>, K, Words>;

/// Concrete cross-file service specialized for the SDK composition root.
type SdkCrossFileService<K, Words, Trees, Prefix, Stores, B, CS, M> =
    SharedCrossFile<CrossFileService<SdkCrossFileEnv<K, Words, Trees, Prefix, Stores, B, CS, M>>>;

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
        words: &mut Dictionary,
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
pub(super) struct SdkScreenEnv<K, Words>(PhantomData<(K, Words)>);

impl<K: Instruments, Words: ryo_language::Dictionaries<Instruments = K>> ScreenEnv
    for SdkScreenEnv<K, Words>
{
    type Dictionaries = Words;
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
pub(super) struct SdkPassEnv<K, Words, Trees, Table>(PhantomData<(K, Words, Trees, Table)>);

impl<
    K: Instruments,
    Words: ryo_language::Dictionaries<Instruments = K>,
    Trees: TreesServicePort,
    Table: TableServicePort + 'static,
> ScreeningPassEnv for SdkPassEnv<K, Words, Trees, Table>
{
    type Trees = Trees;
    type Table = Table;
    type Dictionaries = Words;
    type Screen = SharedScreen<ScreenService<SdkScreenEnv<K, Words>>>;
    type Symbols = SymbolTableService;
    type Instruments = K;
}

/// Static [`ScanEnv`] binding all scan collaborators, stores, and per-worker language openers.
#[derive(Debug)]
pub(super) struct SdkScanEnv<K, Words, Binder, Trees, Prefix, Table, Stores>(
    PhantomData<(K, Words, Binder, Trees, Prefix, Table, Stores)>,
);

impl<
    K: Instruments,
    Words: ryo_language::Dictionaries<Instruments = K>,
    Trees: TreesServicePort,
    Prefix: PrefixServicePort,
    Table: TableServicePort + 'static,
    Stores: TablesServicePort + Clone + Send + 'static,
    Binder: BindServicePort + 'static,
> ScanEnv for SdkScanEnv<K, Words, Binder, Trees, Prefix, Table, Stores>
{
    type Dictionaries = Words;
    type Table = Table;
    type Trees = Trees;
    type Host = RequestHosts;
    type Project = SdkProjectPopulation<K, Words, Stores>;
    type Stores = Stores;
    type Locate = Trees::Locate;
    type Openers = RegisteredOpeners<LanguagePortService<K>>;
    type ScreeningPass = ScreeningPassService<SdkPassEnv<K, Words, Trees, Table>>;
    type Run = SdkRun<K, Words, Prefix>;
    type Bind = Binder;
    type PrepareScreens = SharedScreen<ScreenService<SdkScreenEnv<K, Words>>>;
    type Catalog = CatalogService;
    type Terms = TermsService;
    type Operators = OperatorCatalogService<K>;
    type Symbols = SymbolTableService;
    type Instruments = K;
}

/// Static [`CrossFileEnv`] parameterized over kit `K`, rule budget `B`, cross-file spread
/// `CS`, and missing-contribution resolver `M`.
#[derive(Debug)]
struct SdkCrossFileEnv<K, Words, Trees, Prefix, Stores, B, CS, M> {
    /// Measuring kit type marker.
    kit: PhantomData<(K, Words, Trees, Prefix, Stores)>,
    /// Rule budget type marker.
    budget: PhantomData<B>,
    /// Cross-file spread type marker.
    spread: PhantomData<CS>,
    /// Missing-contribution resolver type marker.
    missing: PhantomData<M>,
}

impl<K, Words, Trees, Prefix, Stores, B, CS, M> CrossFileEnv
    for SdkCrossFileEnv<K, Words, Trees, Prefix, Stores, B, CS, M>
where
    K: Instruments,
    Words: ryo_language::Dictionaries<Instruments = K>,
    Trees: TreesServicePort,
    Prefix: PrefixServicePort,
    Stores: TablesServicePort + Clone + Send + 'static,
    B: RuleBudgetServicePort,
    CS: ryo_engine::CrossFileSpread<Stores::Store>,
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
    type Dictionaries = Words;
    type Trees = Trees;
    type Host = RequestHosts;
    type Language = SharedLanguage<LanguagePortService<K>>;
    type Stores = Stores;
    type Catalog = CatalogService;
    type Description = DescriptionService;
    type Operators = OperatorCatalogService<K>;
    type Symbols = SymbolTableService;
    type Projector = SdkProjector<Self::Instruments>;
    type Run = SdkRun<K, Words, Prefix>;
    type Locate = Trees::Locate;
    type Spread = CS;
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
    type Stores = T::Stores;
    type Host = T::Host;
    type Instruments = T::Instruments;
    type Symbols = T::Symbols;
    type Projector = T::Projector;
    type Dictionaries = T::Dictionaries;

    fn project_population<O>(
        &self,
        programs: &Programs,
        selected: &[RuleOrdinal],
        inputs: ProjectInputs<'_, O>,
    ) -> ProjectPopulation<
        Self::Stores,
        Self::Instruments,
        Self::Symbols,
        Self::Projector,
        Self::Dictionaries,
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
    ) -> Handover<Self::Store> {
        self.0.handover(prefix, absent, vocabularies)
    }

    fn file<'a>(
        &'a self,
        handover: &'a mut Handover<Self::Store>,
    ) -> impl ryo_engine::CrossFileSink<Self::Store, Self::Instruments> + 'a {
        self.0.file(handover)
    }

    fn receive(&self, handover: &mut Handover<Self::Store>) {
        self.0.receive(handover);
    }

    fn cross_file<O>(
        &self,
        run: CrossFileRun<'_, Self::Host, O>,
        handed: Handovers<Self::Store>,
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
    fn connections(&self) -> &[LanguageConnection] {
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
        rows: &mut ryo_language::ProjectFileRows,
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

/// Static zero-erasure `Arc` forwarding wrapper for [`LoadOutboundPort`].
#[derive(Debug)]
struct SharedLoad<T>(Arc<T>);

impl<T> Clone for SharedLoad<T> {
    fn clone(&self) -> Self {
        Self(Arc::clone(&self.0))
    }
}

impl<T: LoadOutboundPort> LoadOutboundPort for SharedLoad<T> {
    fn load(&self, groups: LoadGroups<'_>) -> Vec<LoadedRules> {
        self.0.load(groups)
    }
}

/// Static zero-erasure `Arc` forwarding wrapper for [`PathGlobsOutboundPort`].
#[derive(Debug)]
struct SharedPathGlobs<T>(Arc<T>);

impl<T> Clone for SharedPathGlobs<T> {
    fn clone(&self) -> Self {
        Self(Arc::clone(&self.0))
    }
}

impl<T: PathGlobsOutboundPort> PathGlobsOutboundPort for SharedPathGlobs<T> {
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

/// Static zero-erasure `Arc` forwarding wrapper for [`SessionReportOutboundPort`].
#[derive(Debug)]
struct SharedSessionReport<T>(Arc<T>);

impl<T> Clone for SharedSessionReport<T> {
    fn clone(&self) -> Self {
        Self(Arc::clone(&self.0))
    }
}

impl<T: SessionReportOutboundPort> SessionReportOutboundPort for SharedSessionReport<T> {
    fn round(&self, tally: &RoundTally) {
        self.0.round(tally);
    }
}

/// Static zero-erasure `Arc` forwarding wrapper for [`RefusalOutboundPort`].
#[derive(Debug)]
struct SharedRefusal<T>(Arc<T>);

impl<T> Clone for SharedRefusal<T> {
    fn clone(&self) -> Self {
        Self(Arc::clone(&self.0))
    }
}

impl<T: RefusalOutboundPort> RefusalOutboundPort for SharedRefusal<T> {
    fn refusal(&self, query: &RyoQlQuery, hosted: &[HostedRelation]) -> Refusal {
        self.0.refusal(query, hosted)
    }
}

/// Static `PipelineEnv` over shared once-built engine services and a per-root or memory corpus.
struct SdkQueryEnv<
    K,
    Words,
    Binder,
    Trees,
    Prefix,
    Table,
    Stores,
    B,
    S,
    CS,
    Co,
    M,
    Ld,
    Pg,
    C,
    R,
    Rf,
> {
    /// Measuring kit type marker.
    kit: PhantomData<(K, Words, Binder, Trees, Prefix, Table, Stores)>,
    /// Rule budget type marker.
    budget: PhantomData<B>,
    /// Worker scheduler type marker.
    scheduler: PhantomData<S>,
    /// Cross-file spread type marker.
    spread: PhantomData<CS>,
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

impl<
    K,
    Words,
    Binder: BindServicePort + 'static,
    Trees,
    Prefix,
    Table,
    Stores,
    B,
    S,
    CS,
    Co,
    M,
    Ld,
    Pg,
    C,
    R,
    Rf,
> PipelineEnv
    for SdkQueryEnv<
        K,
        Words,
        Binder,
        Trees,
        Prefix,
        Table,
        Stores,
        B,
        S,
        CS,
        Co,
        M,
        Ld,
        Pg,
        C,
        R,
        Rf,
    >
where
    K: Instruments,
    Words: ryo_language::Dictionaries<Instruments = K>,
    Trees: TreesServicePort,
    Prefix: PrefixServicePort,
    Table: TableServicePort + 'static,
    Stores: TablesServicePort + Clone + Send + 'static,
    B: RuleBudgetServicePort,
    S: SchedulerOutboundPort,
    CS: ryo_engine::CrossFileSpread<Stores::Store>,
    Co: CorpusOutboundPort,
    M: MissingContribution,
    Ld: LoadOutboundPort,
    Pg: PathGlobsOutboundPort,
    C: CacheOutboundPort,
    R: SessionReportOutboundPort,
    Rf: RefusalOutboundPort,
{
    type CrossFile = SdkCrossFileService<K, Words, Trees, Prefix, Stores, B, CS, M>;
    type Scan = SdkScan<K, Words, Binder, Trees, Prefix, Table, Stores>;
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

/// Static `RowsEnv` extending the shared services with a concrete [`MemoryOutboundPort`] and
/// [`SdkHeadings`].
struct SdkRowsEnv<
    K,
    Words,
    L,
    Binder,
    Trees,
    Prefix,
    Table,
    Stores,
    B,
    S,
    CS,
    Co,
    M,
    Ld,
    Pg,
    C,
    R,
    Rf,
    Mem,
> {
    /// Measuring kit type marker.
    kit: PhantomData<(K, Words, Binder, Trees, Prefix, Table, Stores)>,
    /// Lowering service used to derive headings.
    lower: PhantomData<L>,
    /// Rule budget type marker.
    budget: PhantomData<B>,
    /// Worker scheduler type marker.
    scheduler: PhantomData<S>,
    /// Cross-file spread type marker.
    spread: PhantomData<CS>,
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
}

impl<
    K,
    Words,
    L: LowerServicePort + 'static,
    Binder: BindServicePort + 'static,
    Trees,
    Prefix,
    Table,
    Stores,
    B,
    S,
    CS,
    Co,
    M,
    Ld,
    Pg,
    C,
    R,
    Rf,
    Mem,
> RowsEnv
    for SdkRowsEnv<
        K,
        Words,
        L,
        Binder,
        Trees,
        Prefix,
        Table,
        Stores,
        B,
        S,
        CS,
        Co,
        M,
        Ld,
        Pg,
        C,
        R,
        Rf,
        Mem,
    >
where
    K: Instruments,
    Words: ryo_language::Dictionaries<Instruments = K>,
    Trees: TreesServicePort,
    Prefix: PrefixServicePort,
    Table: TableServicePort + 'static,
    Stores: TablesServicePort + Clone + Send + 'static,
    B: RuleBudgetServicePort,
    S: SchedulerOutboundPort,
    CS: ryo_engine::CrossFileSpread<Stores::Store>,
    Co: CorpusOutboundPort,
    M: MissingContribution,
    Ld: LoadOutboundPort,
    Pg: PathGlobsOutboundPort,
    C: CacheOutboundPort,
    R: SessionReportOutboundPort,
    Rf: RefusalOutboundPort,
    Mem: MemoryOutboundPort,
{
    type CrossFile = SdkCrossFileService<K, Words, Trees, Prefix, Stores, B, CS, M>;
    type Scan = SdkScan<K, Words, Binder, Trees, Prefix, Table, Stores>;
    type Language = SharedLanguage<LanguagePortService<K>>;
    type Load = SharedLoad<Ld>;
    type Corpus = Co;
    type PathGlobs = SharedPathGlobs<Pg>;
    type Cache = C;
    type SessionReport = SharedSessionReport<R>;
    type Refusal = SharedRefusal<Rf>;
    type Scheduler = S;
    type Memory = Mem;
    type Headings = RunHeadings<K, L>;
    type Instruments = K;
}

/// Shared operator and screening services for one SDK query.
struct ScanKernels<K: Instruments, Words: ryo_language::Dictionaries<Instruments = K>, Prefix> {
    /// Shared screening service.
    screen: SharedScreen<ScreenService<SdkScreenEnv<K, Words>>>,
    /// Operator catalog shared with the query runners.
    operators: OperatorCatalogService<K>,
    /// Operator graph execution.
    run: SdkRun<K, Words, Prefix>,
}

/// Kernel services built once per composition and shared via `Arc` into scan, cross-file, loader,
/// validator, and headings collaborators without duplicate construction.
struct KernelServices<L, Prefix, K: Instruments, Words: ryo_language::Dictionaries<Instruments = K>>
{
    /// Shared syntax parser service.
    syntax: SharedSyntax<RyoQlSyntaxService<SdkSyntaxEnv<K>>>,
    /// Reusable scan and cross-file collaborators.
    scan: ScanKernels<K, Words, Prefix>,
    /// Kernel preparation service.
    prepare: SdkPrepare<K, Words>,
    /// Shared plan lowering and typing service.
    lower: SharedLower<L>,
    /// Shared front RyoQL check service.
    check: SharedCheck<CheckService<SdkCheckEnv<K>>>,
}

/// A shareable scan with the selected worker services.
type SdkScan<K, Words, Binder, Trees, Prefix, Table, Stores> =
    SharedScan<ScanService<SdkScanEnv<K, Words, Binder, Trees, Prefix, Table, Stores>>>;

/// All constructed collaborators wired together once by [`compose`].
pub(crate) struct ComposedParts<
    K,
    Words,
    Binder: BindServicePort + 'static,
    Trees,
    Prefix,
    Table,
    Stores,
    B,
    S,
    CS,
    M,
    Ports,
> where
    K: Instruments,
    Words: ryo_language::Dictionaries<Instruments = K>,
    Trees: TreesServicePort,
    Prefix: PrefixServicePort,
    Table: TableServicePort + 'static,
    Stores: TablesServicePort + Clone + Send + 'static,
    B: RuleBudgetServicePort,
    S: SchedulerOutboundPort,
    CS: ryo_engine::CrossFileSpread<Stores::Store>,
    M: MissingContribution,
{
    /// Constructed per-file scan engine.
    scan: SdkScan<K, Words, Binder, Trees, Prefix, Table, Stores>,
    /// Constructed cross-file engine.
    cross_file: SdkCrossFileService<K, Words, Trees, Prefix, Stores, B, CS, M>,
    /// Linked languages port shared across query and cross-file execution.
    language: SharedLanguage<LanguagePortService<K>>,
    /// Input and output ports shared across this query worker.
    ports: Ports,
    /// Worker scheduler port.
    scheduler: S,
    /// Measuring kit.
    kit: K,
}

impl<
    K,
    Words,
    Binder: BindServicePort + 'static,
    Trees,
    Prefix,
    Table,
    Stores,
    B,
    S,
    CS,
    M,
    Ld,
    Pg,
    C,
    R,
    Rf,
>
    ComposedParts<
        K,
        Words,
        Binder,
        Trees,
        Prefix,
        Table,
        Stores,
        B,
        S,
        CS,
        M,
        QueryPorts<SharedRunPorts<Ld, Rf, Pg>, QueryOutputs<C, R>>,
    >
where
    K: Instruments,
    Words: ryo_language::Dictionaries<Instruments = K>,
    Trees: TreesServicePort,
    Prefix: PrefixServicePort,
    Table: TableServicePort + 'static,
    Stores: TablesServicePort + Clone + Send + 'static,
    B: RuleBudgetServicePort,
    S: SchedulerOutboundPort + Clone,
    CS: ryo_engine::CrossFileSpread<Stores::Store>,
    M: MissingContribution,
    Ld: LoadOutboundPort,
    Pg: PathGlobsOutboundPort,
    C: CacheOutboundPort + Clone,
    R: SessionReportOutboundPort,
    Rf: RefusalOutboundPort,
{
    /// Builds a `QueryUseCase` from already-composed shared parts and a concrete `corpus`.
    fn instantiate_query_use_case<Co>(
        &self,
        corpus: Co,
    ) -> impl QueryUseCase
    + use<K, Words, Binder, Trees, Prefix, Table, Stores, B, S, CS, Co, M, Ld, Pg, C, R, Rf>
    where
        Co: CorpusOutboundPort,
    {
        ryo_query::factory::new(PipelineParts::<
            SdkQueryEnv<
                K,
                Words,
                Binder,
                Trees,
                Prefix,
                Table,
                Stores,
                B,
                S,
                CS,
                Co,
                M,
                Ld,
                Pg,
                C,
                R,
                Rf,
            >,
        > {
            scan: self.scan.clone(),
            cross_file: self.cross_file.clone(),
            language: self.language.clone(),
            load: self.ports.inputs.load.clone(),
            corpus,
            path_globs: self.ports.inputs.path_globs.clone(),
            cache: self.ports.outputs.cache.clone(),
            session_report: self.ports.outputs.session_report.clone(),
            refusal: self.ports.inputs.refusal.clone(),
            scheduler: self.scheduler.clone(),
            instruments: self.kit.clone(),
        })
        .bind_findings()
    }
}

/// Shared ports needed to create each rooted query use case.
struct QueryPorts<Inputs, Outputs> {
    /// Program loading, refusals and path matching.
    inputs: Inputs,
    /// Cache and session reports.
    outputs: Outputs,
}

/// Supplied collaborators handed into the single [`compose`] function.
pub(crate) struct QueryRunParts<
    K,
    Words,
    Binder: BindServicePort + 'static,
    Trees,
    Prefix,
    Table,
    Stores,
    B,
    S,
    CS,
    M,
    Ports,
> where
    K: Instruments,
    Words: ryo_language::Dictionaries<Instruments = K>,
    Trees: TreesServicePort,
    Prefix: PrefixServicePort,
    Table: TableServicePort + 'static,
    Stores: TablesServicePort + Clone + Send + 'static,
{
    /// Factories selected when registering the providers.
    workers: WorkerFactories<Trees, Words>,
    /// Rule binder selected at the SDK composition root.
    bind: Binder,
    /// Same worker services for file scans and cross-file execution.
    scan: ScanKernels<K, Words, Prefix>,
    /// Shared store factory.
    stores: Stores,
    /// Table operations shared by screening and file scans.
    table: Table,
    /// Root-accurate missing-contribution resolver for cross-file collection.
    missing: M,
    /// Cross-file rule budget guard (unbounded for `Linter`, a resident-memory cap for `Runner`).
    budget: B,
    /// File-scan worker scheduler.
    scheduler: S,
    /// Cross-file spread bound to the selected closed-worker pool.
    spread: CS,
    /// Input and output ports shared across this query worker.
    ports: Ports,
    /// Shared linked-languages port.
    language: SharedLanguage<LanguagePortService<K>>,
    /// Measuring kit.
    kit: K,
}

/// Worker pool selected for closed cross-file queries.
type SdkClosedScheduler<S, K> = ClosedSpreadScheduler<S, SequentialScheduler<K>>;

/// Wire the scan and cross-file services from the ports chosen by the SDK.
pub(crate) fn compose<K, Words, Binder, Trees, Prefix, Table, Stores, B, S, CS, M, Ports>(
    parts: QueryRunParts<K, Words, Binder, Trees, Prefix, Table, Stores, B, S, CS, M, Ports>,
) -> ComposedParts<K, Words, Binder, Trees, Prefix, Table, Stores, B, S, CS, M, Ports>
where
    Binder: BindServicePort + 'static,
    K: Instruments,
    Words: ryo_language::Dictionaries<Instruments = K>,
    Trees: TreesServicePort,
    Prefix: PrefixServicePort,
    Table: TableServicePort + 'static,
    Stores: TablesServicePort + Clone + Send + 'static,
    B: RuleBudgetServicePort,
    S: SchedulerOutboundPort,
    CS: ryo_engine::CrossFileSpread<Stores::Store>,
    M: MissingContribution,
{
    let kit = parts.kit;
    let bind = parts.bind;
    let screen = parts.scan.screen;
    let pass = ScreeningPassService::<SdkPassEnv<K, Words, Trees, Table>>::new(
        screen.clone(),
        SymbolTableService,
        parts.workers.dictionaries.clone(),
        parts.table.clone(),
        &parts.workers.trees,
        kit.clone(),
    );
    let locate = parts.workers.trees.locate();
    let openers = RegisteredOpeners::from_shared(Arc::clone(&parts.language.0));
    let scan = SharedScan(Arc::new(ScanService::<
        SdkScanEnv<K, Words, _, Trees, Prefix, Table, Stores>,
    >::new(ScanParts {
        pass,
        run: parts.scan.run.clone(),
        stores: parts.stores.clone(),
        bind,
        prepare_screens: screen,
        locate: locate.clone(),
        catalog: CatalogService,
        terms: TermsService,
        operators: parts.scan.operators.clone(),
        symbols: SymbolTableService,
        openers,
        table: parts.table,
        dictionaries: parts.workers.dictionaries.clone(),
        trees: parts.workers.trees.clone(),
        instruments: kit.clone(),
    })));
    let cross_file = SharedCrossFile(Arc::new(CrossFileService::<
        SdkCrossFileEnv<K, Words, Trees, Prefix, Stores, B, _, M>,
    >::new(CrossFileParts {
        populations: ryo_engine::ProjectPopulationFactory::default(),
        language: parts.language.clone(),
        stores: parts.stores,
        catalog: CatalogService,
        description: DescriptionService,
        operators: parts.scan.operators,
        symbols: SymbolTableService,
        run: parts.scan.run,
        locate,
        spread: parts.spread,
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
    })));
    ComposedParts {
        scan,
        cross_file,
        language: parts.language,
        ports: parts.ports,
        scheduler: parts.scheduler,
        kit,
    }
}

/// Collects static skipped directory names across all registered languages.
fn language_skips_of(languages: &Languages) -> Arc<[FilePath]> {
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
        S: SchedulerOutboundPort + Clone,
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
    fn build_kernel_services<Words, Trees>(
        &self,
        workers: &WorkerFactories<Trees, Words>,
    ) -> KernelServices<
        impl LowerServicePort + use<K, Words, Trees>,
        impl PrefixServicePort + use<K, Words, Trees>,
        K,
        Words,
    >
    where
        Words: ryo_language::Dictionaries<Instruments = K>,
        Trees: TreesServicePort,
    {
        let dictionaries = &workers.dictionaries;
        let prefix =
            ryo_operators::factory::new(self.kit.clone(), workers.trees.lookup().clone()).prefix();
        let syntax = SharedSyntax(Arc::new(build_syntax(self.kit.clone())));
        let operator_items = ryo_operators::OperatorItems::all();
        let function_items = ryo_operators::FunctionItems::all();
        let compare = CompareService::new(function_items.clone(), self.kit.clone());
        let operators = OperatorCatalogService::new(operator_items, self.kit.clone());
        let kernels = KernelsService::new(
            &operators,
            compare.clone(),
            dictionaries.clone(),
            self.kit.clone(),
        );
        let stops = StopsService::new(function_items, prefix, self.kit.clone());
        let run = RunService::new(kernels.clone(), stops, self.kit.clone());
        let prepare = PrepareService::new(kernels, dictionaries.clone(), self.kit.clone());
        let lower = SharedLower(Arc::new(
            ryo_plan::factory::new(LowerParts {
                sessions: SdkLowerEnv {
                    catalog: CatalogService,
                    operators: operators.clone(),
                    instruments: self.kit.clone(),
                },
                expand: {
                    let arguments = ryo_plan::ArgumentsService::new(self.kit.clone());
                    let parsers =
                        ryo_plan::ParsersService::new(arguments.clone(), self.kit.clone());
                    let text = ryo_plan::TextOpsService::new(
                        arguments.clone(),
                        parsers.clone(),
                        self.kit.clone(),
                    );
                    let calls = ryo_plan::OperatorsService::new(
                        arguments.clone(),
                        parsers,
                        text,
                        self.kit.clone(),
                    );
                    ryo_plan::ExpansionService::new(
                        CatalogService,
                        operators.clone(),
                        arguments,
                        calls,
                        self.kit.clone(),
                    )
                },
                kind_check: ryo_plan::KindCheckService::new(
                    CatalogService,
                    compare.clone(),
                    self.kit.clone(),
                ),
                typing: ryo_plan::factory::new((
                    ryo_relations::factory::new(self.kit.clone()),
                    ryo_plan::factory::new(self.kit.clone()).sessions(),
                ))
                .typing(),
                passes: PassesService::new(self.kit.clone()),
                partition: PartitionService::new(self.kit.clone()),
                instruments: self.kit.clone(),
            })
            .lower(),
        ));
        let check = SharedCheck(Arc::new(CheckService::<SdkCheckEnv<K>>::new(
            syntax.clone(),
            CatalogService,
            operators.clone(),
            ryo_ryoql::ConditionSitesService::new(self.kit.clone()),
            ryo_ryoql::ObservationInputsService::new(self.kit.clone()),
            ryo_ryoql::ValidationService::new(CatalogService, operators.clone(), self.kit.clone()),
            self.kit.clone(),
        )));
        let screen = SharedScreen(Arc::new(ScreenService::<SdkScreenEnv<K, Words>>::new(
            ScreenParts {
                dictionaries: dictionaries.clone(),
                price: PriceService::new(self.kit.clone()),
                clauses: ClausesService::new(self.kit.clone()),
                witness_run: WitnessRunService::new(self.kit.clone()),
                compare,
                exact: ExactService::new(CatalogService, operators.clone(), self.kit.clone()),
                description: DescriptionService,
                instruments: self.kit.clone(),
            },
        )));
        KernelServices {
            syntax,
            scan: ScanKernels {
                screen,
                operators,
                run,
            },
            prepare,
            lower,
            check,
        }
    }

    /// Constructs the shared load, refusal, and path-glob ports once from `kernels` and `language`.
    fn build_shared_ports<Words, Trees, L, Prefix>(
        &self,
        kernels: &KernelServices<L, Prefix, K, Words>,
        language: &SharedLanguage<LanguagePortService<K>>,
        pack_cache: PackCachePolicy,
        workers: &WorkerFactories<Trees, Words>,
    ) -> SharedRunPorts<
        impl LoadOutboundPort + use<K, Words, Trees, L, Prefix>,
        impl RefusalOutboundPort + use<K, Words, Trees, L, Prefix>,
        impl PathGlobsOutboundPort + use<K, Words, Trees, L, Prefix>,
    >
    where
        Trees: TreesServicePort,
        L: LowerServicePort + 'static,
        Words: ryo_language::Dictionaries<Instruments = K>,
    {
        let parse = ryo_ryoql::factory::new(kernels.syntax.clone(), self.kit.clone());
        let loader = ryo_programs::factory::new(ryo_programs::selection::types::LoadParts {
            parse,
            lower: kernels.lower.clone(),
            prepare: kernels.prepare.clone(),
            terms: TermsService,
            catalog: CatalogService,
            dictionaries: workers.dictionaries.clone(),
            instruments: self.kit.clone(),
        })
        .loader();
        let plans = ryo_operators::factory::new(self.kit.clone(), workers.trees.lookup().clone())
            .snapshots();
        let snapshots = ryo_programs::factory::new(ryo_programs::selection::types::SnapshotParts {
            plan_codec: plans,
            dictionaries: workers.dictionaries.clone(),
            instruments: self.kit.clone(),
        })
        .snapshots();
        let load = SharedLoad(Arc::new(
            ryo_query::outbound::load::factory::programs_with_blake3_cache(
                loader,
                CatalogService,
                snapshots,
                pack_cache,
                self.kit.clone(),
            ),
        ));
        let validator = ryo_validate::factory::new(
            kernels.check.clone(),
            kernels.lower.clone(),
            language.clone(),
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

    /// Builds a full production [`Linter`] once, emitting `sdk.linter.new` around composition.
    fn build_linter<C, R, S>(
        self,
        languages: LanguageRegistrations<
            K,
            impl ryo_language::Dictionaries<Instruments = K>,
            impl TreesServicePort,
        >,
        pool: WorkerPool<S>,
        cache: C,
        report: R,
    ) -> Linter<impl LintEntryServicePort>
    where
        C: KeptRun + 'static,
        R: SessionReportOutboundPort + 'static,
        S: SchedulerOutboundPort + 'static,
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
        let closed_workers = shared_cache.closed_workers(pool.workers);
        let scheduler = PoolScheduler::from_owned_pool(pool, self.kit.clone());
        let table = ryo_table::factory::new(self.kit.clone(), IndexSpare::default());
        let stores = build_stores(self.kit.clone(), table.clone());
        let kernels = self.build_kernel_services(&workers);
        let language = SharedLanguage(Arc::new(LanguagePortService::new(linked, self.kit.clone())));
        let shared_ports =
            self.build_shared_ports(&kernels, &language, shared_cache.pack_cache(), &workers);

        let closed_scheduler = self.select_closed_scheduler(closed_workers, &scheduler);
        let bind = ryo_programs::factory::new(ryo_programs::selection::types::BindParts {
            lower: kernels.lower,
            prepare: kernels.prepare,
            catalog: CatalogService,
            dictionaries: workers.dictionaries.clone(),
            instruments: self.kit.clone(),
        })
        .binder();
        let parts = compose(QueryRunParts {
            workers,
            bind,
            scan: kernels.scan,
            table,
            stores,
            missing,
            budget: ryo_engine::factory::new(self.kit.clone()),
            scheduler,
            spread: ryo_query::factory::new((closed_scheduler, self.kit.clone())).spread(),
            language,
            ports: QueryPorts {
                inputs: shared_ports,
                outputs: QueryOutputs {
                    cache: shared_cache.clone(),
                    session_report: SharedSessionReport(Arc::new(report)),
                },
            },
            kit: self.kit.clone(),
        });

        let given_corpus = ryo_query::outbound::corpus::factory::memory(
            Vec::new(),
            GivenProjectInventory::default(),
            self.kit.clone(),
        );
        let given_use_case = parts.instantiate_query_use_case(given_corpus);
        let kit = self.kit;
        let rooted = RootedQuery::new(
            given_use_case,
            move |root: RootPath| {
                let corpus = RoundDiskCorpus::new(root, disk_factory.clone());
                let use_case = parts.instantiate_query_use_case(corpus.clone());
                RootEntry { use_case, corpus }
            },
            shared_cache,
        );
        kit.leave(start, &[]);
        let measured = LintEntryService { inner: rooted, kit };
        Linter { inner: measured }
    }

    /// Builds a composed [`Runner`] over an injected [`MemoryOutboundPort`] so services are wired once and
    /// `memory.budget()` is probed exactly once per [`Runner::run`] invocation.
    fn build_runner_with_memory<S, M, Words, Trees>(
        self,
        languages: LanguageRegistrations<K, Words, Trees>,
        pool: WorkerPool<S>,
        memory_port: M,
    ) -> Runner<impl RunEntryServicePort>
    where
        Trees: TreesServicePort,
        Words: ryo_language::Dictionaries<Instruments = K>,
        S: SchedulerOutboundPort + 'static,
        M: MemoryOutboundPort + 'static,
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
        let kernels = self.build_kernel_services(&workers);
        let headings = collect_named_declarations(&linked.0)
            .map(|named| SdkHeadings::new(kernels.check.clone(), kernels.lower.clone(), named));
        let language = SharedLanguage(Arc::new(LanguagePortService::new(linked, self.kit.clone())));
        let SharedRunPorts {
            load,
            refusal,
            path_globs,
        } = self.build_shared_ports(&kernels, &language, PackCachePolicy::Disabled, &workers);
        let closed_workers = pool.workers;
        let scheduler = PoolScheduler::from_owned_pool(pool, self.kit.clone());
        let closed_scheduler = self.select_closed_scheduler(closed_workers, &scheduler);
        let table = ryo_table::factory::new(self.kit.clone(), IndexSpare::default());
        let stores = build_stores(self.kit.clone(), table.clone());

        let bind = ryo_programs::factory::new(ryo_programs::selection::types::BindParts {
            lower: kernels.lower,
            prepare: kernels.prepare,
            catalog: CatalogService,
            dictionaries: workers.dictionaries.clone(),
            instruments: self.kit.clone(),
        })
        .binder();
        let screen = kernels.scan.screen;
        let pass = ScreeningPassService::<SdkPassEnv<K, Words, Trees, _>>::new(
            screen.clone(),
            SymbolTableService,
            workers.dictionaries.clone(),
            table.clone(),
            &workers.trees,
            self.kit.clone(),
        );
        let locate = workers.trees.locate();
        let openers = RegisteredOpeners::from_shared(Arc::clone(&language.0));
        let scan = SharedScan(Arc::new(ScanService::<
            SdkScanEnv<K, Words, _, Trees, _, _, _>,
        >::new(ScanParts {
            pass,
            run: kernels.scan.run.clone(),
            stores: stores.clone(),
            bind,
            prepare_screens: screen,
            locate: locate.clone(),
            catalog: CatalogService,
            terms: TermsService,
            operators: kernels.scan.operators.clone(),
            symbols: SymbolTableService,
            openers,
            table,
            dictionaries: workers.dictionaries.clone(),
            trees: workers.trees.clone(),
            instruments: self.kit.clone(),
        })));
        let session_report = SharedSessionReport(Arc::new(
            ryo_query::outbound::session_report::factory::off(self.kit.clone()),
        ));

        Runner {
            inner: RunEntryService {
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
                operators: kernels.scan.operators,
                run: kernels.scan.run,
                locate,
                disk_factory,
                missing,
                headings,
                memory_port: SharedMemory::new(memory_port),
                workers,
                kit: self.kit,
            },
        }
    }
}

/// Composed tabular query executor held inside [`Runner`], reusing all once-built services across
/// repeated `run` invocations while probing the injected memory port once per call.
struct RunEntryService<
    K,
    Words,
    L: LowerServicePort + 'static,
    Binder: BindServicePort + 'static,
    Trees,
    Prefix,
    Table,
    Stores,
    S,
    M,
    D,
    F,
    Ld,
    Pg,
    C,
    R,
    Rf,
> where
    K: Instruments,
    Words: ryo_language::Dictionaries<Instruments = K>,
    Trees: TreesServicePort,
    Prefix: PrefixServicePort,
    Table: TableServicePort + 'static,
    Stores: TablesServicePort + Clone + Send + 'static,
    S: SchedulerOutboundPort + Clone,
    M: MemoryOutboundPort,
    D: DiskCorpusFactory,
    F: MissingContribution,
{
    /// Shared per-file scan engine.
    scan: SdkScan<K, Words, Binder, Trees, Prefix, Table, Stores>,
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
    stores: Stores,
    /// Shared operator catalog.
    operators: OperatorCatalogService<K>,
    /// Shared operator runner.
    run: SdkRun<K, Words, Prefix>,
    /// Shared tree locator.
    locate: Trees::Locate,
    /// Disk corpus factory for per-call roots.
    disk_factory: D,
    /// Missing-contribution resolver for cross-file collection.
    missing: F,
    /// Pre-built headings resolver or named-declaration conflict message.
    headings: Result<RunHeadings<K, L>, Message>,
    /// Shared memory port probed once per `run` call.
    memory_port: SharedMemory<M>,
    /// Registration factories retained for per-run cross-file execution.
    workers: WorkerFactories<Trees, Words>,
    /// Active measuring kit.
    kit: K,
}

impl<
    K,
    Words,
    L: LowerServicePort + 'static,
    Binder: BindServicePort + 'static,
    Trees,
    Prefix,
    Table,
    Stores,
    S,
    M,
    D,
    F,
    Ld,
    Pg,
    C,
    R,
    Rf,
> RunEntryServicePort
    for RunEntryService<
        K,
        Words,
        L,
        Binder,
        Trees,
        Prefix,
        Table,
        Stores,
        S,
        M,
        D,
        F,
        Ld,
        Pg,
        C,
        R,
        Rf,
    >
where
    K: Instruments,
    Words: ryo_language::Dictionaries<Instruments = K>,
    Trees: TreesServicePort,
    Prefix: PrefixServicePort,
    Table: TableServicePort + 'static,
    Stores: TablesServicePort + Clone + Send + 'static,
    S: SchedulerOutboundPort + Clone + 'static,
    M: MemoryOutboundPort + 'static,
    D: DiskCorpusFactory + Clone + 'static,
    F: MissingContribution + Clone + 'static,
    Ld: LoadOutboundPort + 'static,
    Pg: PathGlobsOutboundPort + 'static,
    C: CacheOutboundPort + Clone + 'static,
    R: SessionReportOutboundPort + 'static,
    Rf: RefusalOutboundPort + 'static,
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
            ryo_query::factory::new((self.memory_port.clone(), captured_budget, self.kit.clone()))
                .budget();
        let fixed_memory = FixedBudgetMemory::new(self.memory_port.clone(), captured_budget);

        let root_key = canonical_root_key(&request.root)
            .unwrap_or_else(|| RootPath::from(request.root.to_string_lossy().into_owned()));
        let corpus = RoundDiskCorpus::new(root_key, self.disk_factory.clone());

        let cross_file = SharedCrossFile(Arc::new(CrossFileService::<
            SdkCrossFileEnv<K, Words, Trees, Prefix, Stores, _, _, F>,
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
            spread: ryo_query::factory::new((self.closed_scheduler.clone(), self.kit.clone()))
                .spread(),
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

        let rows = ryo_query::factory::new((
            RowsPorts::<
                SdkRowsEnv<
                    K,
                    Words,
                    L,
                    Binder,
                    Trees,
                    Prefix,
                    Table,
                    Stores,
                    _,
                    _,
                    _,
                    _,
                    _,
                    _,
                    _,
                    _,
                    _,
                    _,
                    _,
                >,
            > {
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
        ))
        .bind_rows();
        rows.rows(request)
    }
}

/// Builds a full production [`Linter`] using silent instrumentation (`InstrumentsOff`) and the
/// silent session report sink.
pub(super) fn build_silent_linter<C, S>(
    connections: QueryRunConnections,
    languages: LanguageRegistrations<
        InstrumentsOff,
        impl ryo_language::Dictionaries<Instruments = InstrumentsOff>,
        impl TreesServicePort,
    >,
    pool: WorkerPool<S>,
    cache: C,
) -> Linter<impl LintEntryServicePort>
where
    C: KeptRun + 'static,
    S: SchedulerOutboundPort + 'static,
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
    languages: LanguageRegistrations<
        K,
        impl ryo_language::Dictionaries<Instruments = K>,
        impl TreesServicePort,
    >,
    pool: WorkerPool<S>,
    cache: C,
    report: R,
) -> Linter<impl LintEntryServicePort>
where
    C: KeptRun + 'static,
    K: Instruments,
    R: SessionReportOutboundPort + 'static,
    S: SchedulerOutboundPort + 'static,
{
    RunComposer::new(connections, languages.kit.clone())
        .build_linter(languages, pool, cache, report)
}

/// Builds a full production [`Runner`] once with silent instrumentation (`InstrumentsOff`).
pub(super) fn build_silent_runner<S>(
    connections: QueryRunConnections,
    languages: LanguageRegistrations<
        InstrumentsOff,
        impl ryo_language::Dictionaries<Instruments = InstrumentsOff>,
        impl TreesServicePort,
    >,
    pool: WorkerPool<S>,
    memory: MemoryBudget,
) -> Runner<impl RunEntryServicePort>
where
    S: SchedulerOutboundPort + 'static,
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
    languages: LanguageRegistrations<
        K,
        impl ryo_language::Dictionaries<Instruments = K>,
        impl TreesServicePort,
    >,
    pool: WorkerPool<S>,
    memory: MemoryBudget,
) -> Runner<impl RunEntryServicePort>
where
    K: Instruments,
    S: SchedulerOutboundPort + 'static,
{
    let memory_port = ryo_query::outbound::memory::factory::sysinfo(memory, languages.kit.clone());
    build_runner_with_memory(connections, languages, pool, memory_port)
}

/// Builds a [`Runner`] over an injected [`MemoryOutboundPort`] so tests can verify single-probe and
/// failure-propagation behavior without touching the host OS probe.
pub(super) fn build_runner_with_memory<K, S, M>(
    connections: QueryRunConnections,
    languages: LanguageRegistrations<
        K,
        impl ryo_language::Dictionaries<Instruments = K>,
        impl TreesServicePort,
    >,
    pool: WorkerPool<S>,
    memory_port: M,
) -> Runner<impl RunEntryServicePort>
where
    K: Instruments,
    S: SchedulerOutboundPort + 'static,
    M: MemoryOutboundPort + 'static,
{
    RunComposer::new(connections, languages.kit.clone()).build_runner_with_memory(
        languages,
        pool,
        memory_port,
    )
}

impl<K: Instruments> ryo_ryoql::RyoQlSyntaxEnv for SdkSyntaxEnv<K> {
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

/// Bind the run command's document reader to its recorder.
pub(super) fn build_syntax<I>(kit: I) -> RyoQlSyntaxService<SdkSyntaxEnv<I>>
where
    I: Instruments,
{
    RyoQlSyntaxService::<SdkSyntaxEnv<I>>::new(
        ryo_ryoql::ProgramTextService::new(
            ryo_ryoql::ProgramLineService::new(
                ryo_ryoql::QuerySyntaxService::new(
                    ryo_ryoql::QueryTokensService::new(kit.clone()),
                    kit.clone(),
                ),
                ryo_ryoql::QueryTokensService::new(kit.clone()),
                kit.clone(),
            ),
            ryo_ryoql::ProgramIdentityService::new(kit.clone()),
            kit.clone(),
        ),
        kit,
    )
}

/// Static merge session binding plan lowering collaborators and kit `K`.
#[derive(Debug)]
pub(super) struct SdkLowerEnv<K> {
    /// Source of relation descriptions.
    pub(crate) catalog: CatalogService,
    /// Operators available for logical merging.
    pub(crate) operators: OperatorCatalogService<K>,
    /// Recorder for merge and normalization.
    pub(crate) instruments: K,
}

impl<K: Instruments> ryo_plan::lower::interface::MergeSessionsServicePort for SdkLowerEnv<K> {
    fn merge(&self) -> impl ryo_plan::lower::interface::MergeServicePort {
        let normalization = ryo_plan::factory::new(&self.instruments).canonical();
        ryo_plan::factory::new((
            &self.catalog,
            &self.operators,
            &self.instruments,
            normalization,
        ))
        .merge()
    }
}

/// Heading checks share the same checker and lowering graph as the run.
type RunHeadings<K, L> = SdkHeadings<SharedCheck<CheckService<SdkCheckEnv<K>>>, SharedLower<L>>;

/// Static [`CheckEnv`] binding shared syntax, relation catalog, operator catalog, and kit `K`.
#[derive(Debug)]
pub(super) struct SdkCheckEnv<K>(PhantomData<K>);

impl<K: Instruments> CheckEnv for SdkCheckEnv<K> {
    type Conditions = ryo_ryoql::ConditionSitesService<Self::Instruments>;
    type ObservationInputs = ryo_ryoql::ObservationInputsService<Self::Instruments>;
    type Validation =
        ryo_ryoql::ValidationService<Self::Catalog, Self::Operators, Self::Instruments>;
    type Syntax = SharedSyntax<RyoQlSyntaxService<SdkSyntaxEnv<K>>>;
    type Catalog = CatalogService;
    type Operators = OperatorCatalogService<K>;
    type Instruments = K;
}

/// Destinations retained by a reusable query between invocations.
struct QueryOutputs<C, R> {
    /// Cross-run findings cache.
    cache: C,
    /// Shared session report sink.
    session_report: SharedSessionReport<R>,
}
