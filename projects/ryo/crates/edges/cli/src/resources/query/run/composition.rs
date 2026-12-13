//! Composition root for `query run`: wires `RowsUseCaseImpl`, `ScanService`, `CrossFileService`,
//! `ValidateUseCaseImpl` (for `CliRefusal`), `CliHeadings`, `CliOpeners`, one shared `Stores`,
//! and one shared `SchedulerPort` with zero SDK dependency.

use core::marker::PhantomData;
use ryo_plan::{ArgumentsService, OperatorsService, ParsersService, TextOpsService};
use ryo_relations::catalog::service::CatalogReader;
use ryo_relations::description::service::DescriptionReader;
use ryo_validate::inbound::use_cases::validate::service::ValidationLanguagesService;
use std::sync::Arc;

use instrumentation::Instruments;
use ryo_engine::{
    ClausesService, CrossFileEnv, CrossFileParts, CrossFileService, ExactService, PriceService,
    ProjectPopulation, RuleBudget, ScanEnv, ScanParts, ScanService, ScreenEnv, ScreenParts,
    ScreenService, ScreeningPassEnv, ScreeningPassService, WitnessRunService,
};
use ryo_language::{LanguageConnection, LanguagePortService, RootPath, SymbolTableService};
use ryo_operators::run::service::WorkerStores;
use ryo_operators::{
    CompareService, KernelsService, OperatorCatalogService, PrepareService, RunService,
    StopsService,
};
use ryo_plan::LowerService;
use ryo_plan::lower::service::{LowerEnv, LowerParts};
use ryo_plan::partition::service::PartitionService;
use ryo_plan::passes::service::PassesService;
use ryo_programs::bind::service::BindEnv;
use ryo_programs::load::service::LoadEnv;
use ryo_programs::{BindService, LoadService};
use ryo_query::inbound::use_cases::rows::interface::RowsUseCase;
use ryo_query::{
    CachePort, CorpusPort, LoadPort, MemoryBudget, MemoryBytes, MemoryPort, Message, PathGlobsPort,
    Port, ReadFailure, RefusalPort, RequestHosts, ResidentBudget, RowsEnv, RowsError, RowsPorts,
    SchedulerCrossFileSpread, SchedulerPort, SessionReportPort, SkippedDirectories, WorkerCount,
    WorkersAsked,
};
use ryo_relations::terms::service::VocabularyReader;
use ryo_relations::{CatalogService, DescriptionService, RelationName, TermsService};
use ryo_ryoql::check::service::CheckEnv;
use ryo_ryoql::syntax::service::SyntaxEnv;
use ryo_ryoql::{CheckService, NamedRelationSchema, ParseService, SyntaxService};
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
use ryo_table::{ColumnName, ShapeColumn};
use ryo_tree::LocateService;
use ryo_validate::inbound::use_cases::validate::interface::ValidateUseCase;
use std::rc::Rc;

use super::connections::{
    CliHeadings, CliMissingContribution, CliOpeners, CliRefusal, FixedBudgetMemory, SharedCheck,
    SharedLanguage, SharedLower, SharedMemory, SharedScheduler, SharedScreen, SharedSyntax,
};

/// Concrete store factory backed by `ryo_store`.
type CliStores<I> = WorkerStores<Stores<ColumnPoolService<I>, I, TableWorker<I>>, I>;
/// Project rows and report partials through the same worker kit.
type CliProjector<I> = ryo_relations::form::service::FormService<
    ryo_relations::cells::service::RowEncoder<I>,
    ryo_relations::row_writer::service::RowWriterService<I>,
    I,
>;
/// Concrete project population shared between scan and cross-file services.
type CliProjectPopulation<I> =
    ProjectPopulation<PackedTable, I, SymbolTableService, CliProjector<I>>;
/// Concrete operator runner shared by scan and cross-file services.
type CliRun<I> = RunService<KernelsService<CompareService<I>, I>, StopsService<I>, I>;
/// Concrete operator preparer shared by load and bind services.
type CliPrepare<I> = PrepareService<KernelsService<CompareService<I>, I>, I>;

/// Composition-time settings for one `query run` invocation, separated from per-execution
/// [`ryo_query::RunRequest`].
#[derive(Clone, Debug)]
pub(crate) struct RunSettings {
    /// Repository root directory where the corpus walk starts.
    pub(crate) start: RootPath,
    /// Directories skipped by the corpus walk and missing-contribution scans.
    pub(crate) skipped: SkippedDirectories,
    /// Worker count read from the host machine at process startup.
    pub(crate) machine: WorkerCount,
    /// Memory budget converted from `--memory-budget`.
    pub(crate) memory: MemoryBudget,
}

impl RunSettings {
    /// Derives composition settings from the process `edge` and `--memory-budget`.
    #[must_use = "pass RunSettings into query run composition"]
    pub(crate) fn from_edge<I>(edge: &crate::edge::Edge<I>, memory: MemoryBudget) -> Self {
        Self {
            start: edge.start.clone(),
            skipped: edge.skipped.clone(),
            machine: edge.machine,
            memory,
        }
    }
}

/// One process-scoped worker pool handle shared by `RowsUseCase` and `CrossFileService`.
#[derive(Debug)]
pub(crate) struct Pool<S> {
    /// Shared scheduler handle passed to both scan and cross-file spread.
    pub(crate) scheduler: Arc<S>,
}

/// Builds the run's single Rayon worker pool from `machine`.
#[must_use = "pass Pool into composition::build"]
pub(crate) fn build_pool<I>(machine: WorkerCount, kit: I) -> Pool<impl SchedulerPort + 'static>
where
    I: Instruments,
{
    let count = u32::from(machine).max(1_u32);
    let scheduler = Arc::new(ryo_query::outbound::scheduler::factory::rayon(
        WorkersAsked::from(count),
        kit,
    ));
    Pool { scheduler }
}

/// Result of probing the host memory budget once for a `query run` execution.
#[derive(Debug)]
struct ProbedMemory<M> {
    /// Shared live memory handle.
    shared: SharedMemory<M>,
    /// Budget captured from the single host probe.
    budget: MemoryBytes,
}

/// Probes the host memory budget once and returns the shared memory handle and captured budget.
fn build_memory<I>(
    memory: MemoryBudget,
    kit: I,
) -> Result<ProbedMemory<impl MemoryPort + 'static>, RowsError>
where
    I: Instruments,
{
    let memory_port = ryo_query::outbound::memory::factory::sysinfo(memory, kit);
    let budget = memory_port.budget().map_err(|err| RowsError::Io {
        what: Port::Memory,
        reason: ReadFailure::from(err.to_string()),
    })?;
    Ok(ProbedMemory {
        shared: SharedMemory(Arc::new(memory_port)),
        budget,
    })
}

/// Static [`SyntaxEnv`] binding the CLI's injected kit `I`.
#[derive(Debug)]
pub(crate) struct CliSyntax<I>(PhantomData<fn() -> I>);

impl<I: Instruments> SyntaxEnv for CliSyntax<I> {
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
    type Instruments = I;
}

/// Static [`CheckEnv`] binding shared syntax, relation catalog, operator catalog, and kit `I`.
#[derive(Debug)]
pub(crate) struct CliCheck<I>(PhantomData<fn() -> I>);

impl<I: Instruments> CheckEnv for CliCheck<I> {
    type Syntax = SharedSyntax<SyntaxService<CliSyntax<I>>>;
    type Catalog = CatalogService;
    type Operators = OperatorCatalogService<I>;
    type Instruments = I;
    type Conditions = ryo_ryoql::ConditionSitesService<Self::Instruments>;
    type ObservationInputs = ryo_ryoql::ObservationInputsService<Self::Instruments>;
    type Validation =
        ryo_ryoql::ValidationService<Self::Catalog, Self::Operators, Self::Instruments>;
}

/// Static [`LowerEnv`] binding plan lowering collaborators and kit `I`.
#[derive(Debug)]
pub(crate) struct CliLower<I>(PhantomData<fn() -> I>);

impl<I: Instruments> LowerEnv for CliLower<I> {
    type Catalog = CatalogService;
    type Operators = OperatorCatalogService<I>;
    type Expand = ryo_plan::ExpansionService<
        Self::Catalog,
        Self::Operators,
        ArgumentsService<I>,
        OperatorsService<
            ArgumentsService<I>,
            ParsersService<ArgumentsService<I>, I>,
            TextOpsService<ArgumentsService<I>, ParsersService<ArgumentsService<I>, I>, I>,
            I,
        >,
        I,
    >;
    type KindCheck = ryo_plan::KindCheckService<CatalogService, CompareService<I>, I>;
    type Typing = ryo_plan::TypingService<
        CatalogReader<CatalogService, I>,
        DescriptionReader<DescriptionService, I>,
        VocabularyReader<I>,
        I,
    >;
    type Passes = PassesService<I>;
    type Partition = PartitionService<I>;
    type Instruments = I;
}

/// Static [`LoadEnv`] binding parsing, lowering, preparation, terms, and kit `I`.
#[derive(Debug)]
struct CliLoad<I>(PhantomData<fn() -> I>);

impl<I: Instruments> LoadEnv for CliLoad<I> {
    type Dictionaries = ryo_language::DictionaryFactory<I>;
    type Parse = ParseService<SharedSyntax<SyntaxService<CliSyntax<I>>>, I>;
    type Lower = SharedLower<LowerService<CliLower<I>>>;
    type Prepare = CliPrepare<I>;
    type Terms = TermsService;
    type Instruments = I;
}

/// Static [`BindEnv`] binding lowering, preparation, catalog, and kit `I`.
#[derive(Debug)]
pub(crate) struct CliBind<I>(PhantomData<fn() -> I>);

impl<I: Instruments> BindEnv for CliBind<I> {
    type Dictionaries = ryo_language::DictionaryFactory<I>;
    type Lower = SharedLower<LowerService<CliLower<I>>>;
    type Prepare = CliPrepare<I>;
    type Catalog = CatalogService;
    type Instruments = I;
}

/// Static [`ScreenEnv`] binding pricing, clauses, witness checks, and static catalogs.
#[derive(Debug)]
pub(crate) struct CliScreenEnv<I>(PhantomData<fn() -> I>);

impl<I: Instruments> ScreenEnv for CliScreenEnv<I> {
    type Price = PriceService<I>;
    type Clauses = ClausesService<I>;
    type WitnessRun = WitnessRunService<I>;
    type Compare = CompareService<I>;
    type Exact = ExactService<CatalogService, OperatorCatalogService<I>, I>;
    type Description = DescriptionService;
    type Instruments = I;
}

/// Static [`ScreeningPassEnv`] binding shared screen, symbol table, and kit `I`.
#[derive(Debug)]
pub(crate) struct CliPassEnv<I>(PhantomData<fn() -> I>);

impl<I: Instruments> ScreeningPassEnv for CliPassEnv<I> {
    type Screen = SharedScreen<ScreenService<CliScreenEnv<I>>>;
    type Symbols = SymbolTableService;
    type Instruments = I;
}

/// Static [`ScanEnv`] binding all scan collaborators, stores, and openers.
#[derive(Debug)]
pub(crate) struct CliScanEnv<I>(PhantomData<fn() -> I>);

impl<I: Instruments> ScanEnv for CliScanEnv<I> {
    type Dictionaries = ryo_language::DictionaryFactory<I>;
    type Trees = ryo_tree::FileTreeFactory<I>;
    type Host = RequestHosts;
    type Project = CliProjectPopulation<I>;
    type Stores = CliStores<I>;
    type Locate = LocateService<I>;
    type Openers = CliOpeners<LanguagePortService<I>>;
    type ScreeningPass = ScreeningPassService<CliPassEnv<I>>;
    type Run = CliRun<I>;
    type Bind = BindService<CliBind<I>>;
    type PrepareScreens = SharedScreen<ScreenService<CliScreenEnv<I>>>;
    type Catalog = CatalogService;
    type Terms = TermsService;
    type Operators = OperatorCatalogService<I>;
    type Symbols = SymbolTableService;
    type Instruments = I;
}

/// Static [`CrossFileEnv`] parameterized over kit `I`, budget `B`, shared scheduler `S`, and
/// missing-contribution corpus `Co`.
pub(crate) struct CliCrossFileEnv<I, B, S, Co> {
    /// Measuring kit marker.
    kit: PhantomData<fn() -> I>,
    /// Per-rule resident budget marker.
    budget: PhantomData<fn() -> B>,
    /// Shared scheduler marker.
    scheduler: PhantomData<fn() -> S>,
    /// Missing-contribution disk corpus marker.
    corpus: PhantomData<fn() -> Co>,
}

impl<I, B, S, Co> CrossFileEnv for CliCrossFileEnv<I, B, S, Co>
where
    I: Instruments,
    B: RuleBudget,
    S: SchedulerPort,
    Co: CorpusPort,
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
    type Dictionaries = ryo_language::DictionaryFactory<I>;
    type Trees = ryo_tree::FileTreeFactory<I>;
    type Host = RequestHosts;
    type Language = SharedLanguage<LanguagePortService<I>>;
    type Stores = CliStores<I>;
    type Catalog = CatalogService;
    type Description = DescriptionService;
    type Operators = OperatorCatalogService<I>;
    type Symbols = SymbolTableService;
    type Projector = CliProjector<Self::Instruments>;
    type Run = CliRun<I>;
    type Locate = LocateService<I>;
    type Spread = SchedulerCrossFileSpread<SharedScheduler<S>, I>;
    type Budget = B;
    type Missing = CliMissingContribution<I, Co>;
    type Instruments = I;
}

/// Static [`RowsEnv`] binding every composed collaborator for `query run`.
pub(crate) struct CliRowsEnv<I, B, S, Co, Ld, Pg, C, R, Rf, Mem> {
    /// Measuring kit marker.
    kit: PhantomData<fn() -> I>,
    /// Rule budget marker.
    budget: PhantomData<fn() -> B>,
    /// Shared scheduler marker.
    scheduler: PhantomData<fn() -> S>,
    /// Disk corpus marker.
    corpus: PhantomData<fn() -> Co>,
    /// Rule loader marker.
    load: PhantomData<fn() -> Ld>,
    /// Path globs marker.
    path_globs: PhantomData<fn() -> Pg>,
    /// Cache port marker.
    cache: PhantomData<fn() -> C>,
    /// Session report sink marker.
    session_report: PhantomData<fn() -> R>,
    /// Refusal port marker.
    refusal: PhantomData<fn() -> Rf>,
    /// Memory port marker.
    memory: PhantomData<fn() -> Mem>,
}

impl<I, B, S, Co, Ld, Pg, C, R, Rf, Mem> RowsEnv for CliRowsEnv<I, B, S, Co, Ld, Pg, C, R, Rf, Mem>
where
    I: Instruments,
    B: RuleBudget,
    S: SchedulerPort,
    Co: CorpusPort,
    Ld: LoadPort,
    Pg: PathGlobsPort,
    C: CachePort,
    R: SessionReportPort,
    Rf: RefusalPort,
    Mem: MemoryPort,
{
    type CrossFile = CrossFileService<CliCrossFileEnv<I, B, S, Co>>;
    type Scan = ScanService<CliScanEnv<I>>;
    type Language = SharedLanguage<LanguagePortService<I>>;
    type Load = Ld;
    type Corpus = Co;
    type PathGlobs = Pg;
    type Cache = C;
    type SessionReport = R;
    type Refusal = Rf;
    type Scheduler = SharedScheduler<S>;
    type Memory = Mem;
    type Headings =
        CliHeadings<SharedCheck<CheckService<CliCheck<I>>>, SharedLower<LowerService<CliLower<I>>>>;
    type Instruments = I;
}

/// Pre-computes deduplicated named relation schemas across all linked languages.
fn collect_named_declarations(
    connections: &[LanguageConnection<impl Instruments>],
) -> Result<Vec<NamedRelationSchema>, Message> {
    let mut declared: Vec<NamedRelationSchema> = Vec::new();
    for connection in connections {
        for rel in connection.walk().named_declarations() {
            let name = RelationName::from(String::from(<&str>::from(rel.name)));
            let columns: Vec<ShapeColumn> = rel
                .columns
                .iter()
                .map(|col| ShapeColumn {
                    name: ColumnName::from(String::from(<&str>::from(col.name))),
                    kind: col.kind,
                })
                .collect();
            if let Some(existing) = declared.iter().find(|entry| entry.name == name) {
                if existing.columns != columns {
                    return Err(Message::from(format!(
                        "conflicting named relation `{}` declared with different columns",
                        name.as_ref()
                    )));
                }
                continue;
            }
            declared.push(NamedRelationSchema { name, columns });
        }
    }
    Ok(declared)
}

/// Shared inputs passed to [`build_scan`].
struct ScanBuildInputs<I>
where
    I: Instruments,
{
    /// Language port shared by openers and cross-file execution.
    port: Arc<LanguagePortService<I>>,
    /// Shared plan lowerer.
    lower: SharedLower<LowerService<CliLower<I>>>,
    /// Prepared operator builder.
    prepare: CliPrepare<I>,
    /// Operator runner.
    run: CliRun<I>,
    /// Table store factory.
    stores: CliStores<I>,
    /// Value comparator.
    compare: CompareService<I>,
    /// Operator catalog.
    operators: OperatorCatalogService<I>,
    /// Line/column locator.
    locate: LocateService<I>,
}

/// Composes the per-file [`ScanService`] from shared lower, prepare, compare, and operator tools.
fn build_scan<I>(
    inputs: ScanBuildInputs<I>,
    registered: &crate::languages::Registered<I>,
) -> ScanService<CliScanEnv<I>>
where
    I: Instruments,
{
    let kit = &registered.kit;
    let bind = BindService::<CliBind<I>>::new(
        inputs.lower,
        inputs.prepare,
        CatalogService,
        registered.dictionaries.clone(),
        kit.clone(),
    );
    let screen = SharedScreen(Arc::new(ScreenService::<CliScreenEnv<I>>::new(
        ScreenParts {
            price: PriceService::new(kit.clone()),
            clauses: ClausesService::new(kit.clone()),
            witness_run: WitnessRunService::new(kit.clone()),
            compare: inputs.compare,
            exact: ExactService::new(CatalogService, inputs.operators.clone(), kit.clone()),
            description: DescriptionService,
            instruments: kit.clone(),
        },
    )));
    let pass =
        ScreeningPassService::<CliPassEnv<I>>::new(screen.clone(), SymbolTableService, kit.clone());
    ScanService::<CliScanEnv<I>>::new(ScanParts {
        pass,
        run: inputs.run,
        stores: inputs.stores,
        bind,
        prepare_screens: screen,
        locate: inputs.locate,
        catalog: CatalogService,
        terms: TermsService,
        operators: inputs.operators,
        symbols: SymbolTableService,
        openers: CliOpeners {
            registered: inputs.port,
        },
        dictionaries: registered.dictionaries.clone(),
        trees: registered.trees.clone(),
        instruments: kit.clone(),
    })
}

/// Shared compiler/operator tools reused by `load`, `validate`, `headings`, `scan`, and `cross_file`.
struct QueryTools<I>
where
    I: Instruments,
{
    /// Shared RyoQL syntax service.
    syntax: SharedSyntax<SyntaxService<CliSyntax<I>>>,
    /// Shared RyoQL check service.
    check: SharedCheck<CheckService<CliCheck<I>>>,
    /// Shared plan lowerer.
    lower: SharedLower<LowerService<CliLower<I>>>,
    /// Value comparator.
    compare: CompareService<I>,
    /// Operator catalog.
    operators: OperatorCatalogService<I>,
    /// Operator runner.
    run: CliRun<I>,
    /// Prepared operator builder.
    prepare: CliPrepare<I>,
}

/// Composes the shared RyoQL/plan/operator tools once per run.
fn build_query_tools<I>(kit: &I) -> QueryTools<I>
where
    I: Instruments,
{
    let syntax = SharedSyntax(Arc::new(SyntaxService::<CliSyntax<I>>::new(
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
        kit.clone(),
    )));
    let operator_items = ryo_operators::OperatorItems::all();
    let function_items = ryo_operators::FunctionItems::all();
    let compare = CompareService::new(function_items.clone(), kit.clone());
    let operators = OperatorCatalogService::new(operator_items, kit.clone());
    let kernels = KernelsService::new(&operators, compare.clone(), kit.clone());
    let run = RunService::new(
        kernels.clone(),
        StopsService::new(function_items, kit.clone()),
        kit.clone(),
    );
    let prepare = PrepareService::new(kernels, kit.clone());
    let lower = SharedLower(Arc::new(LowerService::<CliLower<I>>::new(LowerParts {
        catalog: CatalogService,
        operators: operators.clone(),
        expand: {
            let arguments = ArgumentsService::new(kit.clone());
            let parsers = ParsersService::new(arguments.clone(), kit.clone());
            let text = TextOpsService::new(arguments.clone(), parsers.clone(), kit.clone());
            let calls = OperatorsService::new(arguments.clone(), parsers, text, kit.clone());
            ryo_plan::ExpansionService::new(
                CatalogService,
                operators.clone(),
                arguments,
                calls,
                kit.clone(),
            )
        },
        kind_check: ryo_plan::KindCheckService::new(CatalogService, compare.clone(), kit.clone()),
        typing: ryo_plan::TypingService::new(
            CatalogReader::new(CatalogService, kit.clone()),
            DescriptionReader::new(DescriptionService, kit.clone()),
            VocabularyReader::new(kit.clone()),
            kit.clone(),
        ),
        passes: PassesService::new(kit.clone()),
        partition: PartitionService::new(kit.clone()),
        instruments: kit.clone(),
    })));
    let check = SharedCheck(Arc::new(CheckService::<CliCheck<I>>::new(
        syntax.clone(),
        CatalogService,
        operators.clone(),
        ryo_ryoql::ConditionSitesService::new(kit.clone()),
        ryo_ryoql::ObservationInputsService::new(kit.clone()),
        ryo_ryoql::ValidationService::new(CatalogService, operators.clone(), kit.clone()),
        kit.clone(),
    )));
    QueryTools {
        syntax,
        check,
        lower,
        compare,
        operators,
        run,
        prepare,
    }
}

/// Builds the complete `RowsPorts` bundle from `settings`, `registered`, `pool`, and `kit`.
///
/// Exposed crate-privately so composition tests can verify the injected `Arc<S>` scheduler handle
/// directly without starting a Rayon pool.
///
/// # Errors
///
/// Returns [`RowsError::Query`] if linked languages declare conflicting named relations, or
/// [`RowsError::Io`] if probing the host memory budget fails.
pub(crate) fn build_ports<I, S>(
    settings: &RunSettings,
    registered: &crate::languages::Registered<I>,
    pool: Pool<S>,
) -> Result<
    RowsPorts<
        CliRowsEnv<
            I,
            impl RuleBudget + 'static,
            S,
            impl CorpusPort + 'static,
            impl LoadPort + 'static,
            impl PathGlobsPort + 'static,
            impl CachePort + 'static,
            impl SessionReportPort + 'static,
            CliRefusal<impl ValidateUseCase + 'static>,
            impl MemoryPort + 'static,
        >,
    >,
    RowsError,
>
where
    I: Instruments,
    S: SchedulerPort + 'static,
{
    let kit = registered.kit.clone();
    let named = collect_named_declarations(&registered.languages.0)
        .map_err(|reason| RowsError::Query { reason })?;
    let ProbedMemory {
        shared: shared_memory,
        budget: captured_budget,
    } = build_memory(settings.memory, kit.clone())?;
    let resident_budget = ResidentBudget::new(shared_memory.clone(), captured_budget, kit.clone());
    let fixed_memory = FixedBudgetMemory {
        inner: shared_memory,
        captured: captured_budget,
    };

    let languages = registered.languages.clone();
    let language = SharedLanguage(Arc::new(LanguagePortService::new(languages, kit.clone())));
    let tools = build_query_tools(&kit);

    let loader = LoadService::<CliLoad<I>>::new(
        ParseService::new(tools.syntax, kit.clone()),
        tools.lower.clone(),
        tools.prepare.clone(),
        TermsService,
        registered.dictionaries.clone(),
        kit.clone(),
    );
    let load = ryo_query::outbound::load::factory::programs(loader, kit.clone());
    let validator = ryo_validate::inbound::use_cases::validate::use_case::ValidateUseCaseImpl::<
        ryo_validate::inbound::use_cases::validate::use_case::ValidatePorts<_, _, _, I>,
    >::new(
        ryo_validate::outbound::check::factory::ryoql(tools.check.clone(), kit.clone()),
        ryo_validate::outbound::judge::factory::plan(tools.lower.clone(), kit.clone()),
        ValidationLanguagesService::new(language.clone(), kit.clone()),
        kit.clone(),
    );
    let headings = CliHeadings {
        check: tools.check,
        lower: tools.lower.clone(),
        named,
    };

    let stores = worker_stores(kit.clone());
    let locate = LocateService::new(kit.clone());
    let scan = build_scan(
        ScanBuildInputs {
            port: Arc::clone(&language.0),
            lower: tools.lower,
            prepare: tools.prepare,
            run: tools.run.clone(),
            stores: stores.clone(),
            compare: tools.compare,
            operators: tools.operators.clone(),
            locate: locate.clone(),
        },
        registered,
    );

    let shared_scheduler = SharedScheduler(pool.scheduler);
    let cross_file = CrossFileService::<CliCrossFileEnv<I, _, S, _>>::new(CrossFileParts {
        populations: ryo_engine::ProjectPopulationFactory::default(),
        language: language.clone(),
        stores,
        catalog: CatalogService,
        description: DescriptionService,
        operators: tools.operators,
        symbols: SymbolTableService,
        run: tools.run,
        locate,
        spread: SchedulerCrossFileSpread::new(shared_scheduler.clone(), kit.clone()),
        budget: resident_budget,
        missing: CliMissingContribution {
            skipped: settings.skipped.clone(),
            kit: kit.clone(),
            open_corpus: |root: RootPath, skipped: SkippedDirectories, instruments: I| {
                ryo_query::outbound::corpus::factory::ignore(root, Vec::new(), skipped, instruments)
            },
        },
        projector: ryo_relations::form::service::FormService::new(
            ryo_relations::cells::service::RowEncoder::new(kit.clone()),
            ryo_relations::row_writer::service::RowWriterService::new(kit.clone()),
            kit.clone(),
        ),
        dictionaries: registered.dictionaries.clone(),
        trees: registered.trees.clone(),
        instruments: kit.clone(),
    });

    Ok(RowsPorts {
        scan,
        cross_file,
        language,
        load,
        corpus: ryo_query::outbound::corpus::factory::ignore(
            settings.start.clone(),
            Vec::new(),
            settings.skipped.clone(),
            kit.clone(),
        ),
        path_globs: ryo_query::outbound::path_globs::factory::globset(kit.clone()),
        cache: ryo_query::outbound::cache::factory::discard(kit.clone()),
        session_report: ryo_query::outbound::session_report::factory::off(kit),
        refusal: CliRefusal::new(validator),
        scheduler: shared_scheduler,
        memory: fixed_memory,
        headings,
    })
}

/// Composes one [`RowsUseCase`] for a single `query run` invocation over `pool`.
///
/// # Errors
///
/// Returns [`RowsError`] if named relation schemas conflict or the host memory budget cannot be
/// probed.
pub(crate) fn build<I, S>(
    settings: &RunSettings,
    registered: &crate::languages::Registered<I>,
    pool: Pool<S>,
) -> Result<impl RowsUseCase, RowsError>
where
    I: Instruments,
    S: SchedulerPort + 'static,
{
    let ports = build_ports(settings, registered, pool)?;
    Ok(
        ryo_query::inbound::use_cases::rows::use_case::RowsUseCaseImpl::new(
            ports,
            registered.kit.clone(),
        ),
    )
}

/// Builds a fresh Rayon worker pool and wires one [`RowsUseCase`] for `query run`.
///
/// # Errors
///
/// Returns [`RowsError`] if named relation schemas conflict or the host memory budget cannot be
/// probed.
pub(crate) fn build_rows<I>(
    settings: &RunSettings,
    registered: &crate::languages::Registered<I>,
) -> Result<impl RowsUseCase, RowsError>
where
    I: Instruments,
{
    let worker_pool = build_pool(settings.machine, registered.kit.clone());
    build(settings, registered, worker_pool)
}

/// Bind query serialization to this invocation's framing, cell codec and instruments.
pub(super) fn report_writer<I>(
    document: crate::output::render::types::Document,
    kit: I,
) -> impl crate::output::render::interface::ReportWriter
where
    I: Instruments,
{
    crate::output::RowWriter::new(ryo_relations::CellsService, document, kit)
}

/// Bind the worker lifecycle and table pool to the same run.
pub(crate) fn worker_stores<I>(kit: I) -> CliStores<I>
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
