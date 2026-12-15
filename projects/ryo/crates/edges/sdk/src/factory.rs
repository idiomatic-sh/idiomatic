//! Bind caller-selected workflows and assemble the registered SDK query services.
use crate::domain::cache::types::{InProcessStore, KeptRun, SharedKeptRun};
use crate::domain::capacity::types::ClosedSpreadScheduler;
use crate::domain::language::types::WorkerFactories;
use crate::domain::wiring::types::{
    SdkCheckEnv, SdkSyntaxEnv, SharedCheck, SharedCrossFile, SharedLanguage, SharedLoad,
    SharedLower, SharedPathGlobs, SharedRefusal, SharedScreen, SharedSessionReport, SharedSyntax,
};
use crate::query::{
    CacheAdapter, CacheEntryServicePort, InstrumentsOff, LanguageRegistrations, ReportAdapter,
    ReportEntryServicePort, Validator,
};
use crate::resources::query::cache::connections::CacheOpenerServicePort;
use crate::resources::query::cache::types::{CacheInputs, CachePoint, CacheSettingsSchema};
use crate::resources::query::cache::{
    composition as cache_composition, connections as cache_connections,
};
use crate::resources::query::lint::interface::LintEntryServicePort;
use crate::resources::query::lint::types::{LintPoint, Linter};
use crate::resources::query::report::types::{RoundPolicy, SessionLineWriter};
use crate::resources::query::report::{
    composition as report_composition, connections as report_connections,
};
use crate::resources::query::run::connections::{QueryRunConnections, SequentialScheduler};
use crate::resources::query::run::corpus::{
    DiskCorpusFactory, RootEntry, RootedQuery, RoundDiskCorpus, SdkDiskCorpusFactory,
    SdkMissingContribution,
};
use crate::resources::query::run::entry::RepositoryRowsUseCaseImpl;
use crate::resources::query::run::headings::{
    FixedBudgetMemory, SdkHeadings, SdkRefusal, SharedMemory,
};
use crate::resources::query::run::interface::RunEntryServicePort;
use crate::resources::query::run::openers::{RegisteredOpeners, SharedScan};
use crate::resources::query::run::pool::PoolScheduler;
use crate::resources::query::run::types::{
    RootPorts, Runner, SdkCrossFileEnv, SdkQueryEnv, SdkRowsEnv, SdkScanEnv, SdkScanner, WorkerPool,
};
use crate::resources::query::run::{connections, headings};
use crate::resources::query::validate::composition;
use crate::resources::query::validate::interface::ValidateEntryServicePort;
use crate::resources::query::{lint, run};
use core::marker::PhantomData;
use instrumentation::{Instruments, Off};
use ryo_engine::completeness::types::CompletenessInputs;
use ryo_engine::screen::types::{CostInputs, ExactInputs};
use ryo_engine::selection::interface::SelectionServicePort as _;
use ryo_engine::selection::types::WitnessRunInputs;
use ryo_engine::{
    CompletenessParts, CrossFileParts, PopulationParts, ProjectSourceParts, ScanParts, ScreenParts,
    ScreenServicePort, ScreeningPassInputs,
};
use ryo_language::{
    Dictionaries, FilePath, GivenProjectInventory, LanguagePortService, Languages, RootPath,
    SymbolTableService,
};
use ryo_operators::prefix::interface::PrefixServicePort;
use ryo_operators::worker::interface::WorkerServicePort as _;
use ryo_operators::{
    CompareService, FunctionItems, KernelsService, OperatorCatalogService, OperatorItems,
    PrepareService, RunService, StopsService,
};
use ryo_plan::KindCheckService;
use ryo_plan::lower::interface::{LowerServicePort, MergeServicePort, MergeSessionsServicePort};
use ryo_plan::lower::types::LowerParts;
use ryo_programs::selection::interface::SelectionServicePort as _;
use ryo_programs::selection::types::{BindParts, LoadParts, SnapshotParts};
use ryo_query::inbound::use_cases::query::interface::QueryFactoryServicePort as _;
use ryo_query::inbound::use_cases::query::types::PipelineParts;
use ryo_query::inbound::use_cases::rows::types::RowsPorts;
use ryo_query::outbound::cache::factory as stores;
use ryo_query::outbound::cache::types::{CacheBuild, CacheLocation};
use ryo_query::outbound::load::types::PackCachePolicy;
use ryo_query::outbound::session_report::factory as sinks;
use ryo_query::{
    CacheOutboundPort, LoadOutboundPort, MemoryBudget, MemoryBytes, MemoryOutboundPort,
    PathGlobsOutboundPort, RefusalOutboundPort, SchedulerOutboundPort, SessionReportOutboundPort,
    SkippedDirectories, WorkerCount,
};
use ryo_relations::cells::service::RowEncoder;
use ryo_relations::form::service::FormService;
use ryo_relations::row_writer::service::RowWriterService;
use ryo_relations::{CatalogService, DescriptionService, TermsService};
use ryo_ryoql::{
    CheckEnv, CheckService, ConditionSitesService, ObservationInputsService,
    ProgramIdentityService, ProgramLineService, ProgramTextService, QuerySyntaxService,
    QueryTokensService, RyoQlSyntaxEnv, RyoQlSyntaxService, ValidationService,
};
use ryo_table::row_lookup::types::IndexSpare;
use ryo_table::table::interface::TableServicePort;
use ryo_table::table::types::Count;
use ryo_table::tables::interface::TablesServicePort;
use ryo_tree::trees::interface::TreesServicePort;
use ryo_validate::inbound::use_cases::validate::interface::ValidateUseCase;
use std::ops::Deref;
use std::path::PathBuf;
use std::sync::Arc;

/// Build a reusable validation entry. Each request passes the SDK schema before
/// the supplied recorder measures dispatch to the selected workflow.
///
/// Implement [`ValidateUseCase`] from `idiomatic-sh-ryo-validate` and [`Instruments`]
/// from `idiomatic-instrumentation` using versions compatible with the SDK.
/// Import [`crate::query::ValidateEntryServicePort`] to call `validate`.
#[must_use = "call validate on the returned entry"]
pub fn new(
    workflow: impl ValidateUseCase,
    instruments: impl Instruments,
) -> impl ValidateEntryServicePort {
    composition::build(workflow, instruments)
}

impl Validator<()> {
    /// Builds and wires a validator once over `languages` with silent instrumentation.
    ///
    /// Functions borrowing this handle can accept `&Validator<impl ValidateEntryServicePort>`
    /// with both names imported from `ryo::query`.
    #[must_use = "invoke validate() on the constructed Validator"]
    pub fn new(
        languages: LanguageRegistrations<
            InstrumentsOff,
            impl Dictionaries<Instruments = InstrumentsOff>,
            impl TreesServicePort,
        >,
    ) -> Validator<impl ValidateEntryServicePort> {
        Self::instrumented(languages)
    }

    /// Builds and wires a validator once over `languages` while recording instrumentation points
    /// on the registration bundle's kit.
    #[must_use = "invoke validate() on the constructed Validator"]
    pub fn instrumented<I>(
        languages: LanguageRegistrations<
            I,
            impl Dictionaries<Instruments = I>,
            impl TreesServicePort,
        >,
    ) -> Validator<impl ValidateEntryServicePort>
    where
        I: Instruments,
    {
        let kit = languages.kit;
        let syntax = SharedSyntax(Arc::new(syntax(kit.clone())));
        let operators = operator_catalog(kit.clone());
        let check = checker(syntax, &operators, kit.clone());
        let compare = CompareService::new(FunctionItems::all(), kit.clone());
        let lower = lowering(&operators, compare, kit.clone());
        let workflow = ryo_validate::factory::new(
            check,
            lower,
            LanguagePortService::new(Languages(languages.connections), kit.clone()),
            kit.clone(),
        );
        Validator {
            inner: new(workflow, kit),
        }
    }
}

impl<I: Instruments> RyoQlSyntaxEnv for SdkSyntaxEnv<I> {
    type Documents = ProgramTextService<
        ProgramLineService<
            QuerySyntaxService<QueryTokensService<Self::Instruments>, Self::Instruments>,
            QueryTokensService<Self::Instruments>,
            Self::Instruments,
        >,
        ProgramIdentityService<Self::Instruments>,
        Self::Instruments,
    >;
    type Instruments = I;
}

impl<I: Instruments> CheckEnv for SdkCheckEnv<I> {
    type Conditions = ConditionSitesService<Self::Instruments>;
    type ObservationInputs = ObservationInputsService<Self::Instruments>;
    type Validation = ValidationService<Self::Catalog, Self::Operators, Self::Instruments>;
    type Syntax = SharedSyntax<RyoQlSyntaxService<SdkSyntaxEnv<I>>>;
    type Catalog = CatalogService;
    type Operators = OperatorCatalogService<I>;
    type Instruments = I;
}

/// Bind the SDK's RyoQL document reader to its recorder.
pub(crate) fn syntax<I>(kit: I) -> RyoQlSyntaxService<SdkSyntaxEnv<I>>
where
    I: Instruments,
{
    RyoQlSyntaxService::<SdkSyntaxEnv<I>>::new(
        ProgramTextService::new(
            ProgramLineService::new(
                QuerySyntaxService::new(QueryTokensService::new(kit.clone()), kit.clone()),
                QueryTokensService::new(kit.clone()),
                kit.clone(),
            ),
            ProgramIdentityService::new(kit.clone()),
            kit.clone(),
        ),
        kit,
    )
}

/// Static merge session binding plan lowering collaborators and kit `K`.
#[derive(Debug)]
struct MergeSessionsService<K> {
    /// Source of relation descriptions.
    catalog: CatalogService,
    /// Operators available for logical merging.
    operators: OperatorCatalogService<K>,
    /// Recorder for merge and normalization.
    instruments: K,
}

impl<K: Instruments> MergeSessionsServicePort for MergeSessionsService<K> {
    fn merge(&self) -> impl MergeServicePort {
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

/// Resolve operator names from the same catalog used for checking and lowering.
pub(crate) fn operator_catalog<I>(kit: I) -> OperatorCatalogService<I>
where
    I: Instruments,
{
    OperatorCatalogService::new(OperatorItems::all(), kit)
}

/// Wire checking to the selected document reader and operator catalog.
pub(crate) fn checker<I>(
    syntax: SharedSyntax<RyoQlSyntaxService<SdkSyntaxEnv<I>>>,
    operators: &OperatorCatalogService<I>,
    kit: I,
) -> CheckService<SdkCheckEnv<I>>
where
    I: Instruments,
{
    CheckService::<SdkCheckEnv<I>>::new(
        syntax,
        CatalogService,
        operators.clone(),
        ConditionSitesService::new(kit.clone()),
        ObservationInputsService::new(kit.clone()),
        ValidationService::new(CatalogService, operators.clone(), kit.clone()),
        kit,
    )
}

/// Bind lowering once to the query's operators, comparisons and recorder.
pub(crate) fn lowering<I>(
    operators: &OperatorCatalogService<I>,
    compare: CompareService<I>,
    kit: I,
) -> impl LowerServicePort + use<I>
where
    I: Instruments,
{
    ryo_plan::factory::new(LowerParts {
        sessions: MergeSessionsService {
            catalog: CatalogService,
            operators: operators.clone(),
            instruments: kit.clone(),
        },
        expand: {
            let arguments = ryo_plan::factory::new(kit.clone()).arguments();
            let parsers = ryo_plan::factory::new((arguments.clone(), kit.clone())).parsers();
            let text = ryo_plan::factory::new((arguments.clone(), parsers.clone(), kit.clone()))
                .text_ops();
            let calls = ryo_plan::factory::new((arguments.clone(), parsers, text, kit.clone()))
                .operator_calls();
            ryo_plan::factory::new((
                CatalogService,
                operators.clone(),
                arguments,
                calls,
                kit.clone(),
            ))
            .expansion()
        },
        kind_check: KindCheckService::new(CatalogService, compare, kit.clone()),
        typing: ryo_plan::factory::new((
            ryo_relations::factory::new(kit.clone()),
            ryo_plan::factory::new(kit.clone()).sessions(),
        ))
        .typing(),
        passes: ryo_plan::factory::new(kit.clone()).passes(),
        partition: ryo_plan::factory::new(kit.clone()).partition(),
        instruments: kit,
    })
    .lower()
}

/// Keep the selected query constructor private to the root. The SDK entry
/// receives a typed opener and only consumes it when binding the store.
struct StoreFactory<I, F> {
    /// Kit shared by the store and its construction clock.
    kit: I,
    /// The selected adapter constructor, including any fixed file location.
    constructor: F,
    /// Only memory construction has a separate SDK clock.
    clock: Option<CachePoint>,
}

impl<I, F, C> CacheOpenerServicePort for StoreFactory<I, F>
where
    I: Instruments,
    F: FnOnce(I) -> C,
    C: CacheOutboundPort,
{
    type Kit = I;

    fn memory_meter(&self) -> Option<I> {
        self.clock.map(|CachePoint::Memory| self.kit.clone())
    }

    fn open(self) -> impl CacheOutboundPort {
        (self.constructor)(self.kit)
    }
}

impl CacheAdapter<()> {
    /// Apply one constructor and the corresponding walk and pack policy.
    fn bind<I, F, C>(
        kit: I,
        constructor: F,
        clock: Option<CachePoint>,
        inputs: CacheInputs,
    ) -> CacheAdapter<impl CacheEntryServicePort>
    where
        I: Instruments,
        F: FnOnce(I) -> C,
        C: CacheOutboundPort,
    {
        let opener = StoreFactory {
            kit,
            constructor,
            clock,
        };
        CacheAdapter {
            entry: cache_composition::build(opener),
            inputs,
        }
    }

    /// Returns a store that keeps nothing between rounds; suitable for single-call processes.
    #[must_use = "pass the store into Linter::new or Linter::instrumented"]
    pub fn off() -> CacheAdapter<impl CacheEntryServicePort> {
        Self::off_with(Off)
    }

    /// Returns a discard store reporting its cache operations on the caller's kit.
    #[must_use = "pass the store into Linter::new or Linter::instrumented"]
    pub fn off_with<I>(kit: I) -> CacheAdapter<impl CacheEntryServicePort>
    where
        I: Instruments,
    {
        Self::bind(kit, stores::discard, None, CacheInputs::InProcess)
    }

    /// Returns an in-process store that reuses findings across repeated rounds on one `Linter`.
    #[must_use = "pass the store into Linter::new or Linter::instrumented"]
    pub fn memory() -> CacheAdapter<impl CacheEntryServicePort> {
        Self::memory_with(Off)
    }

    /// Returns an in-process findings store instrumented with `kit`.
    #[must_use = "pass the store into Linter::new or Linter::instrumented"]
    pub fn memory_with<I>(kit: I) -> CacheAdapter<impl CacheEntryServicePort>
    where
        I: Instruments,
    {
        Self::bind(
            kit,
            stores::memory,
            Some(CachePoint::Memory),
            CacheInputs::InProcess,
        )
    }

    /// Returns a persistent store at `directory` scoped to the running binary's build identity.
    #[must_use = "pass the store into Linter::new or Linter::instrumented"]
    pub fn at(directory: PathBuf) -> CacheAdapter<impl CacheEntryServicePort> {
        Self::at_with(directory, Off)
    }

    /// Returns a persistent store at `directory` instrumented with `kit`.
    #[must_use = "pass the store into Linter::new or Linter::instrumented"]
    pub fn at_with<I>(directory: PathBuf, kit: I) -> CacheAdapter<impl CacheEntryServicePort>
    where
        I: Instruments,
    {
        Self::at_with_build(directory, CacheBuild::Running, kit)
    }

    /// Resolve the build and directory once for both findings and pack storage.
    pub(crate) fn at_with_build(
        directory: PathBuf,
        build: CacheBuild,
        kit: impl Instruments,
    ) -> CacheAdapter<impl CacheEntryServicePort> {
        let connections = cache_connections::connect();
        let location = CacheLocation::from(CacheSettingsSchema { directory, build });
        let adapter_location = location.clone();
        Self::bind(
            kit,
            move |recorder| stores::file(adapter_location, recorder),
            None,
            CacheInputs::Disk {
                connections,
                location,
            },
        )
    }
}

impl ReportAdapter<()> {
    /// Returns a report sink that discards every round tally.
    #[must_use = "pass the session report sink into Linter::instrumented"]
    pub fn off() -> ReportAdapter<impl ReportEntryServicePort> {
        ReportAdapter {
            writer: (),
            entry: report_composition::build(sinks::off(Off), RoundPolicy::All),
        }
    }

    /// Returns a cloneable `CHECK_SESSION live` sink using silent instrumentation.
    #[must_use = "clone the sink, pass one clone to Linter::instrumented, and write after the run"]
    pub fn check_session_line() -> ReportAdapter<
        impl Clone + Send + Sync + Deref<Target = impl ReportEntryServicePort>,
        SessionLineWriter<InstrumentsOff>,
    > {
        Self::check_session_line_with(Off)
    }

    /// Returns a cloneable `CHECK_SESSION live` sink instrumented with `kit`.
    #[must_use = "clone the sink, pass one clone to Linter::instrumented, and write after the run"]
    pub fn check_session_line_with<I>(
        kit: I,
    ) -> ReportAdapter<
        impl Clone + Send + Sync + Deref<Target = impl ReportEntryServicePort>,
        SessionLineWriter<I>,
    >
    where
        I: Instruments,
    {
        let connection = report_connections::connect().into_session_line();
        let sink = sinks::check_session_line(connection.inner(), kit.clone());
        ReportAdapter {
            entry: Arc::new(report_composition::build(sink, RoundPolicy::NonEmpty)),
            writer: SessionLineWriter {
                connection,
                instruments: kit,
            },
        }
    }

    /// Returns a sink emitting `ryo::node_counters` events using silent instrumentation.
    #[must_use = "pass the session report sink into Linter::instrumented"]
    pub fn node_counters_event() -> ReportAdapter<impl ReportEntryServicePort> {
        Self::node_counters_event_with(Off)
    }

    /// Returns a sink emitting `ryo::node_counters` events instrumented with `kit`.
    #[must_use = "pass the session report sink into Linter::instrumented"]
    pub fn node_counters_event_with(
        kit: impl Instruments,
    ) -> ReportAdapter<impl ReportEntryServicePort> {
        ReportAdapter {
            writer: (),
            entry: report_composition::build(sinks::node_counters_event(kit), RoundPolicy::All),
        }
    }
}

impl Linter<()> {
    /// Builds and wires every part of the linter once with silent instrumentation (`InstrumentsOff`)
    /// and a silent session report sink.
    ///
    /// Functions borrowing this handle can accept `&Linter<impl LintEntryServicePort>`
    /// with both names imported from `ryo::query`.
    #[must_use = "invoke lint() on the constructed Linter"]
    pub fn new<C, S>(
        languages: LanguageRegistrations<
            InstrumentsOff,
            impl Dictionaries<Instruments = InstrumentsOff>,
            impl TreesServicePort,
        >,
        pool: WorkerPool<S>,
        cache: C,
    ) -> Linter<impl LintEntryServicePort>
    where
        C: KeptRun + 'static,
        S: SchedulerOutboundPort + 'static,
    {
        Self::instrumented(
            languages,
            pool,
            cache,
            ryo_query::outbound::session_report::factory::off(InstrumentsOff),
        )
    }

    /// Builds and wires every part of the linter once with the registration bundle's instruments and
    /// session `report` sink.
    #[must_use = "invoke lint() on the constructed Linter"]
    pub fn instrumented<C, K, R, S>(
        languages: LanguageRegistrations<
            K,
            impl Dictionaries<Instruments = K>,
            impl TreesServicePort,
        >,
        pool: WorkerPool<S>,
        cache: C,
        report: R,
    ) -> Linter<impl LintEntryServicePort>
    where
        K: Instruments,
        C: KeptRun + 'static,
        R: SessionReportOutboundPort + 'static,
        S: SchedulerOutboundPort + 'static,
    {
        linter(connections::connect(), languages, pool, cache, report)
    }
}

impl Runner<()> {
    /// Builds and wires a tabular query runner once over `languages`, `pool`, and `memory` with
    /// silent instrumentation (`InstrumentsOff`).
    ///
    /// Functions borrowing this handle can accept `&Runner<impl RunEntryServicePort>`
    /// with both names imported from `ryo::query`.
    #[must_use = "invoke run() on the constructed Runner"]
    pub fn new<S>(
        languages: LanguageRegistrations<
            InstrumentsOff,
            impl Dictionaries<Instruments = InstrumentsOff>,
            impl TreesServicePort,
        >,
        pool: WorkerPool<S>,
        memory: MemoryBudget,
    ) -> Runner<impl RunEntryServicePort>
    where
        S: SchedulerOutboundPort + 'static,
    {
        Self::instrumented(languages, pool, memory)
    }

    /// Builds and wires a tabular query runner once over `languages`, `pool`, and `memory` while
    /// recording instrumentation points on the registration bundle's kit.
    #[must_use = "invoke run() on the constructed Runner"]
    pub fn instrumented<K, S>(
        languages: LanguageRegistrations<
            K,
            impl Dictionaries<Instruments = K>,
            impl TreesServicePort,
        >,
        pool: WorkerPool<S>,
        memory: MemoryBudget,
    ) -> Runner<impl RunEntryServicePort>
    where
        K: Instruments,
        S: SchedulerOutboundPort + 'static,
    {
        let memory_port =
            ryo_query::outbound::memory::factory::sysinfo(memory, languages.kit.clone());
        runner_with_memory(connections::connect(), languages, pool, memory_port)
    }
}

impl<K: Instruments> LanguageRegistrations<K> {
    /// Select the recorder for provider registration, validation, and all query workers.
    #[must_use = "register providers and pass this bundle to an SDK entry"]
    pub fn instrumented(
        kit: K,
    ) -> LanguageRegistrations<K, impl Dictionaries<Instruments = K>, impl TreesServicePort> {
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
fn stores(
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

/// Operator runner reused by file scanning and cross-file evaluation.
type SdkRun<K, Words, Prefix> =
    RunService<KernelsService<CompareService<K>, K, Words>, StopsService<K, Prefix>, K>;
/// Shared scan bound to the selected worker graph.
type SdkScan<Scanner, K, Words, Trees, Prefix> = ScanBinding<
    SharedScan<Scanner>,
    <Trees as TreesServicePort>::Locate,
    K,
    SdkRun<K, Words, Prefix>,
>;
/// Shared operator and screening services for one SDK query.
struct ScanKernels<Sc, K: Instruments, Words: Dictionaries<Instruments = K>, Prefix> {
    /// Shared screening service.
    screen: SharedScreen<Sc>,
    /// Operator catalog shared with the query runners.
    operators: OperatorCatalogService<K>,
    /// Operator graph execution.
    run: SdkRun<K, Words, Prefix>,
}

/// Kernel services built once per composition and shared via `Arc` into scan, cross-file, loader,
/// validator, and headings collaborators without duplicate construction.
struct KernelServices<Sc, L, Prefix, K: Instruments, Words: Dictionaries<Instruments = K>> {
    /// Shared syntax parser service.
    syntax: SharedSyntax<RyoQlSyntaxService<SdkSyntaxEnv<K>>>,
    /// Reusable scan and cross-file collaborators.
    scan: ScanKernels<Sc, K, Words, Prefix>,
    /// Kernel preparation service.
    prepare: PrepareService<KernelsService<CompareService<K>, K, Words>, K, Words>,
    /// Shared plan lowering and typing service.
    lower: SharedLower<L>,
    /// Shared front RyoQL check service.
    check: SharedCheck<CheckService<SdkCheckEnv<K>>>,
}

/// Worker pool selected for closed cross-file queries.
type SdkClosedScheduler<S, K> = ClosedSpreadScheduler<S, SequentialScheduler<K>>;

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

/// Selects the closed cross-file scheduler from `connections.host_workers()` and
/// `closed_workers`.
fn select_closed_scheduler<S, K>(
    connections: QueryRunConnections,
    kit: &K,
    closed_workers: WorkerCount,
    scheduler: &S,
) -> SdkClosedScheduler<S, K>
where
    K: Instruments,
    S: SchedulerOutboundPort + Clone,
{
    let host_cap = u32::from(connections.host_workers()).max(1_u32);
    let effective_closed = u32::from(closed_workers).min(host_cap);
    if effective_closed <= 1_u32 {
        ClosedSpreadScheduler::Single(SequentialScheduler::new(kit.clone()))
    } else {
        ClosedSpreadScheduler::Pooled(scheduler.clone())
    }
}

/// Builds every kernel service once for `kit`.
fn kernel_services<K, Words, Trees>(
    kit: &K,
    workers: &WorkerFactories<Trees, Words>,
) -> KernelServices<
    impl ScreenServicePort + 'static + use<K, Words, Trees>,
    impl LowerServicePort + use<K, Words, Trees>,
    impl PrefixServicePort + use<K, Words, Trees>,
    K,
    Words,
>
where
    K: Instruments,
    Words: Dictionaries<Instruments = K>,
    Trees: TreesServicePort,
{
    let dictionaries = &workers.dictionaries;
    let prefix = ryo_operators::factory::new(kit.clone(), workers.trees.lookup().clone()).prefix();
    let syntax = SharedSyntax(Arc::new(syntax(kit.clone())));
    let function_items = FunctionItems::all();
    let compare = CompareService::new(function_items.clone(), kit.clone());
    let operators = operator_catalog(kit.clone());
    let kernels = KernelsService::new(
        &operators,
        compare.clone(),
        dictionaries.clone(),
        kit.clone(),
    );
    let stops = StopsService::new(function_items, prefix, kit.clone());
    let run = RunService::new(kernels.clone(), stops, kit.clone());
    let prepare = PrepareService::new(kernels, dictionaries.clone(), kit.clone());
    let lower = SharedLower(Arc::new(lowering(&operators, compare.clone(), kit.clone())));
    let check = SharedCheck(Arc::new(checker(syntax.clone(), &operators, kit.clone())));
    let screen = SharedScreen(Arc::new(
        ryo_engine::factory::new(ScreenParts {
            dictionaries: dictionaries.clone(),
            price: ryo_engine::factory::new(CostInputs {
                compactor: ryo_engine::factory::new(kit.clone()).compact(),
                price: Count::from,
                instruments: kit.clone(),
            })
            .cost(),
            clauses: ryo_engine::factory::new(kit.clone()).clauses(),
            witness_run: ryo_engine::factory::new(WitnessRunInputs {
                guards: ryo_engine::factory::new(kit.clone()).probe(),
                instruments: kit.clone(),
            })
            .witness_run(),
            compare,
            exact: ryo_engine::factory::new(ExactInputs {
                catalog: CatalogService,
                operators: operators.clone(),
                instruments: kit.clone(),
            })
            .exact(),
            description: DescriptionService,
            instruments: kit.clone(),
        })
        .screen(),
    ));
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
fn shared_ports<Sc, K, Words, Trees, L, Prefix>(
    kit: &K,
    kernels: &KernelServices<Sc, L, Prefix, K, Words>,
    language: &SharedLanguage<LanguagePortService<K>>,
    pack_cache: PackCachePolicy,
    workers: &WorkerFactories<Trees, Words>,
) -> SharedRunPorts<
    impl LoadOutboundPort + use<Sc, K, Words, Trees, L, Prefix>,
    impl RefusalOutboundPort + use<Sc, K, Words, Trees, L, Prefix>,
    impl PathGlobsOutboundPort + use<Sc, K, Words, Trees, L, Prefix>,
>
where
    K: Instruments,
    Trees: TreesServicePort,
    L: LowerServicePort + 'static,
    Words: Dictionaries<Instruments = K>,
{
    let parse = ryo_ryoql::factory::new(kernels.syntax.clone(), kit.clone());
    let loader = ryo_programs::factory::new(LoadParts {
        parse,
        lower: kernels.lower.clone(),
        prepare: kernels.prepare.clone(),
        terms: TermsService,
        catalog: CatalogService,
        dictionaries: workers.dictionaries.clone(),
        instruments: kit.clone(),
    })
    .loader();
    let plans =
        ryo_operators::factory::new(kit.clone(), workers.trees.lookup().clone()).snapshots();
    let snapshots = ryo_programs::factory::new(SnapshotParts {
        plan_codec: plans,
        dictionaries: workers.dictionaries.clone(),
        instruments: kit.clone(),
    })
    .snapshots();
    let load = SharedLoad(Arc::new(
        ryo_query::outbound::load::factory::programs_with_blake3_cache(
            loader,
            CatalogService,
            snapshots,
            pack_cache,
            kit.clone(),
        ),
    ));
    let validator = ryo_validate::factory::new(
        kernels.check.clone(),
        kernels.lower.clone(),
        language.clone(),
        kit.clone(),
    );
    let refusal = SharedRefusal(Arc::new(SdkRefusal::new(validator)));
    let path_globs = SharedPathGlobs(Arc::new(ryo_query::outbound::path_globs::factory::globset(
        kit.clone(),
    )));
    SharedRunPorts {
        load,
        refusal,
        path_globs,
    }
}

/// Builds a full production [`Linter`] once, emitting `sdk.linter.new` around composition.
fn linter<K, C, R, S, Words, Trees>(
    connections: QueryRunConnections,
    languages: LanguageRegistrations<K, Words, Trees>,
    pool: WorkerPool<S>,
    cache: C,
    report: R,
) -> Linter<impl LintEntryServicePort>
where
    K: Instruments,
    C: KeptRun + 'static,
    Words: Dictionaries<Instruments = K>,
    Trees: TreesServicePort,
    R: SessionReportOutboundPort + 'static,
    S: SchedulerOutboundPort + 'static,
{
    let kit = languages.kit;
    let start = kit.enter(LintPoint::Registration.into());
    let workers = languages.workers;
    let linked = Languages(languages.connections);
    let language_skips = language_skips_of(&linked);
    let shared_cache = SharedKeptRun::new(cache);
    let disk_factory = disk_corpus(language_skips, shared_cache.clone(), kit.clone());
    let missing = SdkMissingContribution::new(disk_factory.clone());
    let closed_workers = shared_cache.closed_workers(pool.workers());
    let scheduler = PoolScheduler::from_owned_pool(pool, kit.clone());
    let table = ryo_table::factory::new(kit.clone(), IndexSpare::default());
    let stores = stores(kit.clone(), table.clone());
    let kernels = kernel_services(&kit, &workers);
    let language = SharedLanguage(Arc::new(LanguagePortService::new(linked, kit.clone())));
    let shared_ports = shared_ports(
        &kit,
        &kernels,
        &language,
        shared_cache.pack_cache(),
        &workers,
    );

    let closed_scheduler = select_closed_scheduler(connections, &kit, closed_workers, &scheduler);
    let ScanBinding {
        operators,
        classifier,
        run,
        scan,
        locate,
    } = scan(kernels, &workers, table, &stores, &language, &kit);
    let budget = ryo_engine::factory::new(kit.clone()).budget();
    let spread = ryo_query::factory::new((closed_scheduler, kit.clone())).spread();

    let sources = ProjectSourceParts {
        language: Arc::new(language.clone()),
        stores: Arc::new(stores),
        catalog: Arc::new(CatalogService),
        symbols: Arc::new(SymbolTableService),
        dictionaries: workers.dictionaries.clone(),
        instruments: kit.clone(),
    };
    let coordinator = CrossFileParts::<SdkCrossFileEnv<K, Words, Trees, _, _, _, _, _>, _, _> {
        completeness: CompletenessParts {
            runner: run,
            operators,
            classifier: ryo_engine::factory::new(classifier).completeness(),
        },
        locate,
        spread,
        budget,
        missing,
        trees: workers.trees.clone(),
        population: ryo_engine::factory::new(PopulationParts {
            description: DescriptionService,
            projector: FormService::new(
                RowEncoder::new(kit.clone()),
                RowWriterService::new(kit.clone()),
                kit.clone(),
            ),
            sources,
        })
        .population(),
    };
    let cross_file = SharedCrossFile(Arc::new(ryo_engine::factory::new(coordinator).cross_file()));

    let parts = PipelineParts::<SdkQueryEnv<K, Words, _, _, _, _, _, _, _, _, _, _>> {
        scan,
        cross_file,
        language,
        scheduler,
        load: shared_ports.load,
        path_globs: shared_ports.path_globs,
        refusal: shared_ports.refusal,
        cache: shared_cache.clone(),
        session_report: SharedSessionReport(Arc::new(report)),
        corpus: ryo_query::outbound::corpus::factory::memory(
            Vec::new(),
            GivenProjectInventory::default(),
            kit.clone(),
        ),
        instruments: kit.clone(),
    };
    let roots = RootPorts::new(&parts);
    let given_use_case = ryo_query::factory::new(parts).bind_findings();

    let rooted = RootedQuery::new(
        given_use_case,
        move |root: RootPath| {
            let corpus = RoundDiskCorpus::new(root, disk_factory.clone());
            let use_case = ryo_query::factory::new(roots.at(corpus.clone())).bind_findings();
            RootEntry { use_case, corpus }
        },
        shared_cache,
    );
    kit.leave(start, &[]);

    Linter {
        inner: lint::composition::build(rooted, kit),
    }
}

/// Builds a composed [`Runner`] over an injected [`MemoryOutboundPort`] so services are wired once and
/// `memory.budget()` is probed exactly once per [`Runner::run`] invocation.
pub(crate) fn runner_with_memory<K, S, M, Words, Trees>(
    connections: QueryRunConnections,
    languages: LanguageRegistrations<K, Words, Trees>,
    pool: WorkerPool<S>,
    memory_port: M,
) -> Runner<impl RunEntryServicePort>
where
    K: Instruments,
    Trees: TreesServicePort,
    Words: Dictionaries<Instruments = K>,
    S: SchedulerOutboundPort + 'static,
    M: MemoryOutboundPort + 'static,
{
    let kit = languages.kit;
    let workers = languages.workers;
    let linked = Languages(languages.connections);
    let language_skips = language_skips_of(&linked);
    let cache = SharedKeptRun::new(InProcessStore::new(
        ryo_query::outbound::cache::factory::discard(kit.clone()),
    ));
    let disk_factory = disk_corpus(language_skips, cache.clone(), kit.clone());
    let missing = SdkMissingContribution::new(disk_factory.clone());
    let kernels = kernel_services(&kit, &workers);
    let headings = headings::collect_named_declarations(&linked.0)
        .map(|named| SdkHeadings::new(kernels.check.clone(), kernels.lower.clone(), named));
    let language = SharedLanguage(Arc::new(LanguagePortService::new(linked, kit.clone())));
    let pack_cache = PackCachePolicy::Disabled;
    let ports = shared_ports(&kit, &kernels, &language, pack_cache, &workers);
    let closed_workers = pool.workers();
    let scheduler = PoolScheduler::from_owned_pool(pool, kit.clone());
    let closed_scheduler = select_closed_scheduler(connections, &kit, closed_workers, &scheduler);
    let table = ryo_table::factory::new(kit.clone(), IndexSpare::default());
    let stores = stores(kit.clone(), table.clone());

    let binding = scan(kernels, &workers, table, &stores, &language, &kit);
    let session_report = SharedSessionReport(Arc::new(
        ryo_query::outbound::session_report::factory::off(kit.clone()),
    ));

    let memory_port = SharedMemory::new(memory_port);
    let memory = memory_port.clone();

    let instruments = kit.clone();
    let session = headings.map(|headings| {
        move |root_key: RootPath, captured_budget: MemoryBytes| {
            let resident_budget =
                ryo_query::factory::new((memory_port.clone(), captured_budget, kit.clone()))
                    .budget();
            let fixed_memory = FixedBudgetMemory::new(memory_port.clone(), captured_budget);

            let corpus = RoundDiskCorpus::new(root_key, disk_factory.clone());

            let sources = ProjectSourceParts {
                language: Arc::new(language.clone()),
                stores: Arc::new(stores.clone()),
                catalog: Arc::new(CatalogService),
                symbols: Arc::new(SymbolTableService),
                dictionaries: workers.dictionaries.clone(),
                instruments: kit.clone(),
            };
            let coordinator =
                CrossFileParts::<SdkCrossFileEnv<K, Words, Trees, _, _, _, _, _>, _, _> {
                    completeness: CompletenessParts {
                        runner: binding.run.clone(),
                        operators: binding.operators.clone(),
                        classifier: ryo_engine::factory::new(binding.classifier.clone())
                            .completeness(),
                    },
                    locate: binding.locate.clone(),
                    spread: ryo_query::factory::new((closed_scheduler.clone(), kit.clone()))
                        .spread(),
                    budget: resident_budget,
                    missing: missing.clone(),
                    trees: workers.trees.clone(),
                    population: ryo_engine::factory::new(PopulationParts {
                        description: DescriptionService,
                        projector: FormService::new(
                            RowEncoder::new(kit.clone()),
                            RowWriterService::new(kit.clone()),
                            kit.clone(),
                        ),
                        sources,
                    })
                    .population(),
                };
            let cross_file =
                SharedCrossFile(Arc::new(ryo_engine::factory::new(coordinator).cross_file()));

            ryo_query::factory::new((
                RowsPorts::<SdkRowsEnv<SdkQueryEnv<K, Words, _, _, _, _, _, _, _, _, _, _>, _, _>> {
                    scan: binding.scan.clone(),
                    cross_file,
                    language: language.clone(),
                    load: ports.load.clone(),
                    corpus,
                    path_globs: ports.path_globs.clone(),
                    cache: cache.clone(),
                    session_report: session_report.clone(),
                    refusal: ports.refusal.clone(),
                    scheduler: scheduler.clone(),
                    memory: fixed_memory,
                    headings: headings.clone(),
                },
                kit.clone(),
            ))
            .bind_rows()
        }
    });
    let workflow = RepositoryRowsUseCaseImpl {
        memory,
        bind: session,
    };
    Runner {
        inner: run::composition::build(workflow, instruments),
    }
}
/// Typed file scan and its matching cross-file locator.
struct ScanBinding<S, L, K, O> {
    /// Operator vocabulary shared by the scan and project workers.
    operators: OperatorCatalogService<K>,
    /// Recorder for incomplete-input classification.
    classifier: CompletenessInputs<K>,
    /// Shared operator execution.
    run: O,
    /// The worker scanner.
    scan: S,
    /// The locator retained for cross-file execution.
    locate: L,
}
/// Assemble one scan with the same catalog, workers and locator used across files.
fn scan<Sc, K, Words, Prefix, L, Trees, Table, Stores>(
    services: KernelServices<Sc, L, Prefix, K, Words>,
    workers: &WorkerFactories<Trees, Words>,
    table: Table,
    stores: &Stores,

    language: &SharedLanguage<LanguagePortService<K>>,
    kit: &K,
) -> SdkScan<
    impl SdkScanner<K, Words, Stores> + use<Sc, K, Words, Prefix, L, Trees, Table, Stores>,
    K,
    Words,
    Trees,
    Prefix,
>
where
    Sc: ScreenServicePort + 'static,
    K: Instruments,
    Words: Dictionaries<Instruments = K>,
    Prefix: PrefixServicePort,
    L: LowerServicePort + 'static,
    Trees: TreesServicePort,
    Table: TableServicePort + 'static,
    Stores: TablesServicePort + Clone + Send + 'static,
{
    let bind = ryo_programs::factory::new(BindParts {
        lower: services.lower,
        prepare: services.prepare,
        catalog: CatalogService,
        dictionaries: workers.dictionaries.clone(),
        instruments: kit.clone(),
    })
    .binder();
    let kernels = services.scan;
    let operators = kernels.operators;
    let classifier = CompletenessInputs {
        instruments: kit.clone(),
    };
    let screen = kernels.screen;
    let pass = ryo_engine::factory::new(ScreeningPassInputs {
        screen: screen.clone(),
        symbols: SymbolTableService,
        dictionaries: workers.dictionaries.clone(),
        table: table.clone(),
        lookup: workers.trees.lookup().clone(),
        instruments: kit.clone(),
    })
    .screening_pass();

    let openers = RegisteredOpeners::from_shared(Arc::clone(&language.0));
    let locate = workers.trees.locate();
    let scan = SharedScan(Arc::new(
        ryo_engine::factory::new(ScanParts::<
            SdkScanEnv<Sc, K, Words, _, Trees, Prefix, Table, Stores>,
            _,
            _,
        > {
            pass,
            completeness: CompletenessParts {
                runner: kernels.run.clone(),
                operators: operators.clone(),
                classifier: ryo_engine::factory::new(classifier.clone()).completeness(),
            },
            stores: stores.clone(),
            bind,
            prepare_screens: screen,
            locate: locate.clone(),
            catalog: CatalogService,
            terms: TermsService,
            symbols: SymbolTableService,
            openers,
            table,
            dictionaries: workers.dictionaries.clone(),
            trees: workers.trees.clone(),
            instruments: kit.clone(),
        })
        .scan(),
    ));
    ScanBinding {
        operators,
        classifier,
        run: kernels.run,
        scan,
        locate,
    }
}

/// Open one disk corpus per repository and reuse the configured cache and recorder.
fn disk_corpus<C, K>(
    language_skips: Arc<[FilePath]>,
    cache: SharedKeptRun<C>,
    kit: K,
) -> impl DiskCorpusFactory + Clone
where
    C: KeptRun + 'static,
    K: Instruments,
{
    SdkDiskCorpusFactory {
        language_skips,
        cache,
        kit,
        open_corpus: |root: RootPath, skipped: SkippedDirectories, instruments: K| {
            ryo_query::outbound::corpus::factory::ignore(root, Vec::new(), skipped, instruments)
        },
        corpus: PhantomData,
    }
}
