//! Worker and query types shared by lint and run.

use super::connections::{DefaultScheduler, PoolHandle};
use super::openers::{RegisteredOpeners, SharedScan};
use crate::domain::wiring::types::{
    SharedCrossFile, SharedLanguage, SharedLoad, SharedPathGlobs, SharedRefusal, SharedScreen,
    SharedSessionReport,
};
use core::fmt;
use core::marker::PhantomData;
use instrumentation::Instruments;
use ryo_engine::cross_file::interface::RuleBudgetServicePort;
use ryo_engine::{
    ClausesService, CrossFileEnv, CrossFileService, ExactService, MissingContribution,
    PriceService, ProjectPopulation, ScanEnv, ScanService, ScreenEnv, ScreenService,
    ScreeningPassEnv, ScreeningPassService, WitnessRunService,
};
use ryo_language::{LanguagePortService, SymbolTableService};
use ryo_operators::prefix::interface::PrefixServicePort;
use ryo_operators::{
    CompareService, KernelsService, OperatorCatalogService, RunService, StopsService,
};
use ryo_programs::bind::interface::BindServicePort;
use ryo_query::inbound::use_cases::query::types::{PipelineEnv, PipelineParts};
use ryo_query::inbound::use_cases::rows::types::RowsEnv;
use ryo_query::{
    CacheOutboundPort, CorpusOutboundPort, LoadOutboundPort, MemoryOutboundPort,
    PathGlobsOutboundPort, RefusalOutboundPort, RequestHosts, SchedulerOutboundPort,
    SessionReportOutboundPort, WorkerCount,
};
use ryo_relations::{CatalogService, DescriptionService, TermsService};
use ryo_table::table::interface::TableServicePort;
use ryo_table::tables::interface::TablesServicePort;
use ryo_tree::trees::interface::TreesServicePort;
use std::sync::Arc;

/// Worker pool and concurrency count chosen by the caller for query execution.
///
/// The SDK never creates a global pool; callers construct a pool once via [`From<Workers>`],
/// [`WorkerPool::default_with`], [`WorkerPool::with_workers`], [`WorkerPool::current_thread`], or
/// [`WorkerPool::over`], and may call [`WorkerPool::verify`] to eagerly validate thread-pool
/// creation.
pub struct WorkerPool<S = DefaultScheduler> {
    /// Shareable handle to the underlying scheduler.
    pub(super) scheduler: Arc<S>,
    /// Worker concurrency count advertised to closed cross-file spreads.
    pub(super) workers: WorkerCount,
    /// Owned Rayon pool connection retained for re-binding into `Linter::instrumented` or
    /// `Runner::instrumented` when constructed via the uninstrumented `From<Workers>` path.
    pub(super) rebindable_connection: Option<PoolHandle>,
}

impl<S> WorkerPool<S> {
    /// Returns the resolved worker concurrency count of this pool.
    #[must_use = "inspect the pool's effective worker count"]
    pub const fn workers(&self) -> WorkerCount {
        self.workers
    }
}

impl<S> Clone for WorkerPool<S> {
    fn clone(&self) -> Self {
        Self {
            scheduler: Arc::clone(&self.scheduler),
            workers: self.workers,
            rebindable_connection: self.rebindable_connection.clone(),
        }
    }
}

impl<S> fmt::Debug for WorkerPool<S> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct(stringify!(WorkerPool))
            .field(stringify!(workers), &self.workers)
            .finish_non_exhaustive()
    }
}

/// Composed tabular RyoQL query runner wired once at construction and safe to share across threads.
///
/// ```
/// use ryo::query::{InstrumentsOff, LanguageRegistrations, MemoryBudget, Runner, WorkerPool};
///
/// let _runner = Runner::new(
///     LanguageRegistrations::instrumented(instrumentation::Off),
///     WorkerPool::current_thread(InstrumentsOff),
///     MemoryBudget::Unbounded,
/// );
/// ```
pub struct Runner<U> {
    /// Composed tabular run executor built once in `new` or `instrumented`.
    pub(crate) inner: U,
}

impl<U> fmt::Debug for Runner<U> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct(stringify!(Runner)).finish_non_exhaustive()
    }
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

/// Static [`ScreenEnv`] binding pricing, clauses, witness checks, and static catalogs.
#[derive(Debug)]
pub(crate) struct SdkScreenEnv<K, Words>(PhantomData<(K, Words)>);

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
pub(crate) struct SdkPassEnv<K, Words, Trees, Table>(PhantomData<(K, Words, Trees, Table)>);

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
pub(crate) struct SdkScanEnv<K, Words, Binder, Trees, Prefix, Table, Stores>(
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
pub(crate) struct SdkCrossFileEnv<K, Words, Trees, Prefix, Stores, B, CS, M> {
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

/// Static `PipelineEnv` over shared once-built engine services and a per-root or memory corpus.
pub(crate) struct SdkQueryEnv<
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
    type CrossFile = SharedCrossFile<
        CrossFileService<SdkCrossFileEnv<K, Words, Trees, Prefix, Stores, B, CS, M>>,
    >;
    type Scan = SharedScan<ScanService<SdkScanEnv<K, Words, Binder, Trees, Prefix, Table, Stores>>>;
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

/// Use exactly the query pipeline selected by the SDK plus the per-run budget and headings.
pub(crate) struct SdkRowsEnv<E, Mem, H>(PhantomData<(E, Mem, H)>);

impl<E, Mem, H> RowsEnv for SdkRowsEnv<E, Mem, H>
where
    E: PipelineEnv,
    Mem: MemoryOutboundPort,
    H: ryo_query::QueryHeadingsOutboundPort,
{
    type CrossFile = E::CrossFile;
    type Scan = E::Scan;
    type Language = E::Language;
    type Load = E::Load;
    type Corpus = E::Corpus;
    type PathGlobs = E::PathGlobs;
    type Cache = E::Cache;
    type SessionReport = E::SessionReport;
    type Refusal = E::Refusal;
    type Scheduler = E::Scheduler;
    type Memory = Mem;
    type Headings = H;
    type Instruments = E::Instruments;
}

/// Substitute only the supplied corpus when a lint session opens another repository.
pub(crate) struct CorpusEnv<E, C>(PhantomData<(E, C)>);

impl<E: PipelineEnv, C: CorpusOutboundPort> PipelineEnv for CorpusEnv<E, C> {
    type CrossFile = E::CrossFile;
    type Scan = E::Scan;
    type Language = E::Language;
    type Load = E::Load;
    type Corpus = C;
    type PathGlobs = E::PathGlobs;
    type Cache = E::Cache;
    type SessionReport = E::SessionReport;
    type Refusal = E::Refusal;
    type Scheduler = E::Scheduler;
    type Instruments = E::Instruments;
}

/// Copy the bound query ports when the first disk request opens a new root.
pub(crate) struct RootPorts<E: PipelineEnv> {
    /// Per-file scanner.
    scan: E::Scan,
    /// Cross-file engine.
    cross_file: E::CrossFile,
    /// Registered languages.
    language: E::Language,
    /// Rule loader.
    load: E::Load,
    /// Repository glob compiler.
    path_globs: E::PathGlobs,
    /// Result cache.
    cache: E::Cache,
    /// Round reporter.
    session_report: E::SessionReport,
    /// Query diagnostic provider.
    refusal: E::Refusal,
    /// Worker scheduling policy.
    scheduler: E::Scheduler,
    /// Active measurement kit.
    instruments: E::Instruments,
}
impl<E: PipelineEnv> RootPorts<E>
where
    E::Scan: Clone,
    E::CrossFile: Clone,
    E::Language: Clone,
    E::Load: Clone,
    E::PathGlobs: Clone,
    E::Cache: Clone,
    E::SessionReport: Clone,
    E::Refusal: Clone,
    E::Scheduler: Clone,
{
    /// Retain the same services as the in-memory query.
    pub(crate) fn new(parts: &PipelineParts<E>) -> Self {
        Self {
            scan: parts.scan.clone(),
            cross_file: parts.cross_file.clone(),
            language: parts.language.clone(),
            load: parts.load.clone(),
            path_globs: parts.path_globs.clone(),
            cache: parts.cache.clone(),
            session_report: parts.session_report.clone(),
            refusal: parts.refusal.clone(),
            scheduler: parts.scheduler.clone(),
            instruments: parts.instruments.clone(),
        }
    }
    /// Reuse the bound ports with a disk corpus for this repository.
    pub(crate) fn at<C>(&self, corpus: C) -> PipelineParts<CorpusEnv<E, C>>
    where
        C: CorpusOutboundPort,
    {
        PipelineParts {
            scan: self.scan.clone(),
            cross_file: self.cross_file.clone(),
            language: self.language.clone(),
            load: self.load.clone(),
            path_globs: self.path_globs.clone(),
            cache: self.cache.clone(),
            session_report: self.session_report.clone(),
            refusal: self.refusal.clone(),
            scheduler: self.scheduler.clone(),
            instruments: self.instruments.clone(),
            corpus,
        }
    }
}

/// Public run entry measurements.
pub(super) enum RunPoint {
    /// Forward a checked request to the bound workflow.
    Dispatch,
}
impl From<RunPoint> for instrumentation::PointName {
    fn from(point: RunPoint) -> Self {
        match point {
            RunPoint::Dispatch => {
                const { instrumentation::point_literal(super::constants::RUN_DISPATCH) }
            }
        }
    }
}
