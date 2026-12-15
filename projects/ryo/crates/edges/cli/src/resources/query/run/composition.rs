//! Composition root for `query run`: wires `RowsUseCase`, `ScanService`, `CrossFileService`,
//! `ValidateUseCaseImpl` (for `CliRefusal`), `CliHeadings`, `CliOpeners`, one shared `Stores`,
//! and one shared `SchedulerOutboundPort` with zero SDK dependency.

use core::marker::PhantomData;
use ryo_plan::{ArgumentsService, OperatorsService, ParsersService, TextOpsService};
use ryo_query::inbound::use_cases::query::interface::QueryFactoryServicePort as _;
use ryo_query::inbound::use_cases::rows::types::RowsEnv;
use ryo_query::inbound::use_cases::rows::types::RowsPorts;
use ryo_relations::catalog::service::CatalogReader;
use ryo_relations::description::service::DescriptionReader;
use ryo_validate::factory::ValidationFactory as _;
use std::sync::Arc;

use instrumentation::Instruments;
use ryo_engine::{
    ClausesService, CrossFileEnv, CrossFileParts, CrossFileService, ExactService, PriceService,
    ProjectPopulation, RuleBudget, ScanEnv, ScanParts, ScanService, ScreenEnv, ScreenParts,
    ScreenService, ScreeningPassEnv, ScreeningPassService, WitnessRunService,
};
use ryo_language::{LanguageConnection, LanguagePortService, RootPath, SymbolTableService};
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
    CacheOutboundPort, CorpusOutboundPort, LoadOutboundPort, MemoryBudget, MemoryBytes,
    MemoryOutboundPort, Message, PathGlobsOutboundPort, Port, ReadFailure, RefusalOutboundPort,
    RequestHosts, RowsError, SchedulerOutboundPort, SessionReportOutboundPort, SkippedDirectories,
    WorkerCount, WorkersAsked,
};
use ryo_relations::terms::service::VocabularyReader;
use ryo_relations::{
    CatalogService, DescriptionService, TermsService, description::types::RelationName,
};
use ryo_ryoql::check::service::CheckEnv;
use ryo_ryoql::syntax::service::SyntaxEnv;
use ryo_ryoql::{CheckService, NamedRelationSchema, ParseService, SyntaxService};
use ryo_table::pack_tables::interface::PackTablesServicePort as PackTables;
use ryo_table::row_lookup::types::IndexSpare;
use ryo_table::table::interface::TableServicePort;
use ryo_table::table::types::{ColumnName, ShapeColumn};
use ryo_table::tables::interface::TablesServicePort;
use ryo_tree::trees::interface::TreesServicePort;

use super::connections::{
    CliHeadings, CliMissingContribution, CliOpeners, CliRefusal, FixedBudgetMemory, SharedCheck,
    SharedLanguage, SharedLower, SharedMemory, SharedScheduler, SharedScreen, SharedSyntax,
};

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
type CliProjector<I> = ryo_relations::form::service::FormService<
    ryo_relations::cells::service::RowEncoder<I>,
    ryo_relations::row_writer::service::RowWriterService<I>,
    I,
>;
/// Concrete project population shared between scan and cross-file services.
type CliProjectPopulation<I, Words, Stores> = ProjectPopulation<
    <<Stores as TablesServicePort>::Store as PackTables>::Packed,
    I,
    SymbolTableService,
    CliProjector<I>,
    Words,
>;
/// Concrete operator runner shared by scan and cross-file services.
type CliRun<I, Words> = RunService<KernelsService<CompareService<I>, I, Words>, StopsService<I>, I>;
/// Concrete operator preparer shared by load and bind services.
type CliPrepare<I, Words> = PrepareService<KernelsService<CompareService<I>, I, Words>, I, Words>;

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
    pub(crate) fn from_edge<I, R, Words, Trees>(
        edge: &crate::edge::Edge<I, R, Words, Trees>,
        memory: MemoryBudget,
    ) -> Self {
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
pub(crate) fn build_pool<I>(
    machine: WorkerCount,
    kit: I,
) -> Pool<impl SchedulerOutboundPort + 'static>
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
) -> Result<ProbedMemory<impl MemoryOutboundPort + 'static>, RowsError>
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
    type Conditions = ryo_ryoql::ConditionSitesService<Self::Instruments>;
    type ObservationInputs = ryo_ryoql::ObservationInputsService<Self::Instruments>;
    type Validation =
        ryo_ryoql::ValidationService<Self::Catalog, Self::Operators, Self::Instruments>;
    type Syntax = SharedSyntax<SyntaxService<CliSyntax<I>>>;
    type Catalog = CatalogService;
    type Operators = OperatorCatalogService<I>;
    type Instruments = I;
}

/// Static [`LowerEnv`] binding plan lowering collaborators and kit `I`.
#[derive(Debug)]
pub(crate) struct CliLower<I> {
    /// Source of relation descriptions.
    catalog: CatalogService,
    /// Operators available for logical merging.
    operators: OperatorCatalogService<I>,
    /// Recorder for merge and normalization.
    instruments: I,
}

impl<I: Instruments> LowerEnv for CliLower<I> {
    type Expand = ryo_plan::ExpansionService<
        CatalogService,
        OperatorCatalogService<I>,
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
        ryo_plan::factory::QuerySessions<I>,
    >;
    type Passes = PassesService<I>;
    type Partition = PartitionService<I>;
    type Instruments = I;
}

impl<I: Instruments> ryo_plan::lower::interface::MergeSessionsServicePort for CliLower<I> {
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

/// Static [`LoadEnv`] binding parsing, lowering, preparation, terms, and kit `I`.
#[derive(Debug)]
struct CliLoad<I, Words>(PhantomData<fn() -> (I, Words)>);

impl<I: Instruments, Words: ryo_language::Dictionaries<Instruments = I>> LoadEnv
    for CliLoad<I, Words>
{
    type Dictionaries = Words;
    type Parse = ParseService<SharedSyntax<SyntaxService<CliSyntax<I>>>, I>;
    type Lower = SharedLower<LowerService<CliLower<I>>>;
    type Prepare = CliPrepare<I, Words>;
    type Terms = TermsService;
    type Instruments = I;
}

/// Static [`BindEnv`] binding lowering, preparation, catalog, and kit `I`.
#[derive(Debug)]
pub(crate) struct CliBind<I, Words>(PhantomData<fn() -> (I, Words)>);

impl<I: Instruments, Words: ryo_language::Dictionaries<Instruments = I>> BindEnv
    for CliBind<I, Words>
{
    type Dictionaries = Words;
    type Lower = SharedLower<LowerService<CliLower<I>>>;
    type Prepare = CliPrepare<I, Words>;
    type Catalog = CatalogService;
    type Instruments = I;
}

/// Static [`ScreenEnv`] binding pricing, clauses, witness checks, and static catalogs.
#[derive(Debug)]
pub(crate) struct CliScreenEnv<I, Words>(PhantomData<fn() -> (I, Words)>);

impl<I: Instruments, Words: ryo_language::Dictionaries<Instruments = I>> ScreenEnv
    for CliScreenEnv<I, Words>
{
    type Dictionaries = Words;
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
pub(crate) struct CliPassEnv<I, Words, Trees, Table>(PhantomData<fn() -> (I, Words, Trees, Table)>);

impl<
    I: Instruments,
    Words: ryo_language::Dictionaries<Instruments = I>,
    Trees: TreesServicePort,
    Table: TableServicePort + 'static,
> ScreeningPassEnv for CliPassEnv<I, Words, Trees, Table>
{
    type Trees = Trees;
    type Table = Table;
    type Dictionaries = Words;
    type Screen = SharedScreen<ScreenService<CliScreenEnv<I, Words>>>;
    type Symbols = SymbolTableService;
    type Instruments = I;
}

/// Static [`ScanEnv`] binding all scan collaborators, stores, and openers.
#[derive(Debug)]
pub(crate) struct CliScanEnv<I, Words, Trees, Table, Stores>(
    PhantomData<fn() -> (I, Words, Trees, Table, Stores)>,
);

impl<
    I: Instruments,
    Words: ryo_language::Dictionaries<Instruments = I>,
    Trees: TreesServicePort,
    Table: TableServicePort + 'static,
    Stores: TablesServicePort + Clone + Send + 'static,
> ScanEnv for CliScanEnv<I, Words, Trees, Table, Stores>
{
    type Dictionaries = Words;
    type Table = Table;
    type Trees = Trees;
    type Host = RequestHosts;
    type Project = CliProjectPopulation<I, Words, Stores>;
    type Stores = Stores;
    type Locate = Trees::Locate;
    type Openers = CliOpeners<LanguagePortService<I>>;
    type ScreeningPass = ScreeningPassService<CliPassEnv<I, Words, Trees, Table>>;
    type Run = CliRun<I, Words>;
    type Bind = BindService<CliBind<I, Words>>;
    type PrepareScreens = SharedScreen<ScreenService<CliScreenEnv<I, Words>>>;
    type Catalog = CatalogService;
    type Terms = TermsService;
    type Operators = OperatorCatalogService<I>;
    type Symbols = SymbolTableService;
    type Instruments = I;
}

/// Static [`CrossFileEnv`] parameterized over kit `I`, budget `B`, spread `Sp`, and
/// missing-contribution corpus `Co`.
struct CliCrossFileEnv<I, Words, Trees, Stores, B, Sp, Co> {
    /// Measuring kit marker.
    kit: PhantomData<fn() -> (I, Words, Trees, Stores)>,
    /// Per-rule resident budget marker.
    budget: PhantomData<fn() -> B>,
    /// Cross-file spread marker.
    spread: PhantomData<fn() -> Sp>,
    /// Missing-contribution disk corpus marker.
    corpus: PhantomData<fn() -> Co>,
}

impl<I, Words, Trees, Stores, B, Sp, Co> CrossFileEnv
    for CliCrossFileEnv<I, Words, Trees, Stores, B, Sp, Co>
where
    I: Instruments,
    Words: ryo_language::Dictionaries<Instruments = I>,
    Trees: TreesServicePort,
    Stores: TablesServicePort + Clone + Send + 'static,
    B: RuleBudget,
    Sp: ryo_engine::CrossFileSpread<Stores::Store>,
    Co: CorpusOutboundPort,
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
    type Language = SharedLanguage<LanguagePortService<I>>;
    type Stores = Stores;
    type Catalog = CatalogService;
    type Description = DescriptionService;
    type Operators = OperatorCatalogService<I>;
    type Symbols = SymbolTableService;
    type Projector = CliProjector<Self::Instruments>;
    type Run = CliRun<I, Words>;
    type Locate = Trees::Locate;
    type Spread = Sp;
    type Budget = B;
    type Missing = CliMissingContribution<I, Co>;
    type Instruments = I;
}

/// Static [`RowsEnv`] binding every composed collaborator for `query run`.
struct CliRowsEnv<I, Words, Trees, Table, Stores, B, S, Sp, Co, Ld, Pg, C, R, Rf, Mem> {
    /// Measuring kit marker.
    kit: PhantomData<fn() -> (I, Words, Trees, Table, Stores)>,
    /// Rule budget marker.
    budget: PhantomData<fn() -> B>,
    /// Shared scheduler marker.
    scheduler: PhantomData<fn() -> S>,
    /// Cross-file spread marker.
    spread: PhantomData<fn() -> Sp>,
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

impl<I, Words, Trees, Table, Stores, B, S, Sp, Co, Ld, Pg, C, R, Rf, Mem> RowsEnv
    for CliRowsEnv<I, Words, Trees, Table, Stores, B, S, Sp, Co, Ld, Pg, C, R, Rf, Mem>
where
    I: Instruments,
    Words: ryo_language::Dictionaries<Instruments = I>,
    Trees: TreesServicePort,
    Table: TableServicePort + 'static,
    Stores: TablesServicePort + Clone + Send + 'static,
    B: RuleBudget,
    S: SchedulerOutboundPort,
    Sp: ryo_engine::CrossFileSpread<Stores::Store>,
    Co: CorpusOutboundPort,
    Ld: LoadOutboundPort,
    Pg: PathGlobsOutboundPort,
    C: CacheOutboundPort,
    R: SessionReportOutboundPort,
    Rf: RefusalOutboundPort,
    Mem: MemoryOutboundPort,
{
    type CrossFile = CrossFileService<CliCrossFileEnv<I, Words, Trees, Stores, B, Sp, Co>>;
    type Scan = ScanService<CliScanEnv<I, Words, Trees, Table, Stores>>;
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
    connections: &[LanguageConnection],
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
struct ScanBuildInputs<I, Words, Trees, Table, Stores>
where
    I: Instruments,
    Words: ryo_language::Dictionaries<Instruments = I>,
    Trees: TreesServicePort,
    Table: TableServicePort + 'static,
    Stores: TablesServicePort + Clone + Send + 'static,
{
    /// Language port shared by openers and cross-file execution.
    port: Arc<LanguagePortService<I>>,
    /// Shared plan lowerer.
    lower: SharedLower<LowerService<CliLower<I>>>,
    /// Prepared operator builder.
    prepare: CliPrepare<I, Words>,
    /// Operator runner.
    run: CliRun<I, Words>,
    /// Table store factory.
    stores: Stores,
    /// Table operations shared by screening and file scans.
    table: Table,
    /// Value comparator.
    compare: CompareService<I>,
    /// Operator catalog.
    operators: OperatorCatalogService<I>,
    /// Line/column locator.
    locate: Trees::Locate,
}

/// Composes the per-file [`ScanService`] from shared lower, prepare, compare, and operator tools.
fn build_scan<I, Words, Trees, Table, Stores>(
    inputs: ScanBuildInputs<I, Words, Trees, Table, Stores>,
    registered: &crate::languages::Registered<I, Words, Trees>,
) -> ScanService<CliScanEnv<I, Words, Trees, Table, Stores>>
where
    I: Instruments,
    Words: ryo_language::Dictionaries<Instruments = I>,
    Trees: TreesServicePort,
    Table: TableServicePort + 'static,
    Stores: TablesServicePort + Clone + Send + 'static,
{
    let kit = &registered.kit;
    let bind = BindService::<CliBind<I, Words>>::new(
        inputs.lower,
        inputs.prepare,
        CatalogService,
        registered.dictionaries.clone(),
        kit.clone(),
    );
    let screen = SharedScreen(Arc::new(ScreenService::<CliScreenEnv<I, Words>>::new(
        ScreenParts {
            dictionaries: registered.dictionaries.clone(),
            price: PriceService::new(kit.clone()),
            clauses: ClausesService::new(kit.clone()),
            witness_run: WitnessRunService::new(kit.clone()),
            compare: inputs.compare,
            exact: ExactService::new(CatalogService, inputs.operators.clone(), kit.clone()),
            description: DescriptionService,
            instruments: kit.clone(),
        },
    )));
    let pass = ScreeningPassService::<CliPassEnv<I, Words, Trees, Table>>::new(
        screen.clone(),
        SymbolTableService,
        registered.dictionaries.clone(),
        inputs.table.clone(),
        registered.trees.clone(),
        kit.clone(),
    );
    ScanService::<CliScanEnv<I, Words, Trees, Table, Stores>>::new(ScanParts {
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
        table: inputs.table,
        dictionaries: registered.dictionaries.clone(),
        trees: registered.trees.clone(),
        instruments: kit.clone(),
    })
}

/// Shared compiler/operator tools reused by `load`, `validate`, `headings`, `scan`, and `cross_file`.
struct QueryTools<I, Words>
where
    I: Instruments,
    Words: ryo_language::Dictionaries<Instruments = I>,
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
    run: CliRun<I, Words>,
    /// Prepared operator builder.
    prepare: CliPrepare<I, Words>,
}

/// Bind the run command's document reader to its recorder.
pub(super) fn build_syntax<I>(kit: I) -> SyntaxService<CliSyntax<I>>
where
    I: Instruments,
{
    SyntaxService::<CliSyntax<I>>::new(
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

/// Composes the shared RyoQL/plan/operator tools once per run.
fn build_query_tools<I, Words>(kit: &I, dictionaries: &Words) -> QueryTools<I, Words>
where
    I: Instruments,
    Words: ryo_language::Dictionaries<Instruments = I>,
{
    let syntax = SharedSyntax(Arc::new(build_syntax(kit.clone())));
    let operator_items = ryo_operators::OperatorItems::all();
    let function_items = ryo_operators::FunctionItems::all();
    let compare = CompareService::new(function_items.clone(), kit.clone());
    let operators = OperatorCatalogService::new(operator_items, kit.clone());
    let kernels = KernelsService::new(
        &operators,
        compare.clone(),
        dictionaries.clone(),
        kit.clone(),
    );
    let run = RunService::new(
        kernels.clone(),
        StopsService::new(function_items, kit.clone()),
        kit.clone(),
    );
    let prepare = PrepareService::new(kernels, dictionaries.clone(), kit.clone());
    let lower = SharedLower(Arc::new(
        ryo_plan::factory::new(LowerParts {
            sessions: CliLower {
                catalog: CatalogService,
                operators: operators.clone(),
                instruments: kit.clone(),
            },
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
            kind_check: ryo_plan::KindCheckService::new(
                CatalogService,
                compare.clone(),
                kit.clone(),
            ),
            typing: ryo_plan::factory::new((
                CatalogReader::new(CatalogService, kit.clone()),
                DescriptionReader::new(DescriptionService, kit.clone()),
                VocabularyReader::new(kit.clone()),
                ryo_plan::factory::QuerySessions(kit.clone()),
            ))
            .typing(),
            passes: PassesService::new(kit.clone()),
            partition: PartitionService::new(kit.clone()),
            instruments: kit.clone(),
        })
        .lower(),
    ));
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
pub(crate) fn build_ports<I, Words, Trees, S>(
    settings: &RunSettings,
    registered: &crate::languages::Registered<I, Words, Trees>,
    pool: Pool<S>,
) -> Result<
    RowsPorts<
        impl RowsEnv<Instruments = I, Scheduler = SharedScheduler<S>> + use<I, Words, Trees, S>,
    >,
    RowsError,
>
where
    I: Instruments,
    Words: ryo_language::Dictionaries<Instruments = I>,
    Trees: TreesServicePort,
    S: SchedulerOutboundPort + 'static,
{
    let kit = registered.kit.clone();
    let named = collect_named_declarations(&registered.languages.0)
        .map_err(|reason| RowsError::Query { reason })?;
    let memory = build_memory(settings.memory, kit.clone())?;
    let resident_budget =
        ryo_query::factory::new((memory.shared.clone(), memory.budget, kit.clone())).budget();
    let fixed_memory = FixedBudgetMemory {
        inner: memory.shared,
        captured: memory.budget,
    };

    let languages = registered.languages.clone();
    let language = SharedLanguage(Arc::new(LanguagePortService::new(languages, kit.clone())));
    let tools = build_query_tools(&kit, &registered.dictionaries);

    let loader = LoadService::<CliLoad<I, Words>>::new(
        ParseService::new(tools.syntax, kit.clone()),
        tools.lower.clone(),
        tools.prepare.clone(),
        TermsService,
        registered.dictionaries.clone(),
        kit.clone(),
    );
    let load = ryo_query::outbound::load::factory::programs(loader, kit.clone());
    let validator = ryo_validate::factory::new((
        ryo_validate::factory::new((tools.check.clone(), kit.clone())).check(),
        ryo_validate::factory::new((tools.lower.clone(), kit.clone())).judge(),
        ryo_validate::factory::new((language.clone(), kit.clone())).languages(),
        kit.clone(),
    ))
    .validate();
    let headings = CliHeadings {
        check: tools.check,
        lower: tools.lower.clone(),
        named,
    };

    let table = ryo_table::factory::new(kit.clone(), IndexSpare::default());
    let stores = build_stores(kit.clone(), table.clone());
    let locate = registered.trees.locate();
    let scan = build_scan(
        ScanBuildInputs {
            port: Arc::clone(&language.0),
            lower: tools.lower,
            prepare: tools.prepare,
            run: tools.run.clone(),
            table,
            stores: stores.clone(),
            compare: tools.compare,
            operators: tools.operators.clone(),
            locate: locate.clone(),
        },
        registered,
    );

    let shared_scheduler = SharedScheduler(pool.scheduler);
    let cross_file =
        CrossFileService::<CliCrossFileEnv<I, Words, Trees, _, _, _, _>>::new(CrossFileParts {
            populations: ryo_engine::ProjectPopulationFactory::default(),
            language: language.clone(),
            stores,
            catalog: CatalogService,
            description: DescriptionService,
            operators: tools.operators,
            symbols: SymbolTableService,
            run: tools.run,
            locate,
            spread: ryo_query::factory::new((shared_scheduler.clone(), kit.clone())).spread(),
            budget: resident_budget,
            missing: CliMissingContribution {
                skipped: settings.skipped.clone(),
                kit: kit.clone(),
                open_corpus: |root: RootPath, skipped: SkippedDirectories, instruments: I| {
                    ryo_query::outbound::corpus::factory::ignore(
                        root,
                        Vec::new(),
                        skipped,
                        instruments,
                    )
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

    Ok(
        RowsPorts::<CliRowsEnv<I, Words, Trees, _, _, _, S, _, _, _, _, _, _, _, _>> {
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
        },
    )
}

/// Composes one [`RowsUseCase`] for a single `query run` invocation over `pool`.
///
/// # Errors
///
/// Returns [`RowsError`] if named relation schemas conflict or the host memory budget cannot be
/// probed.
pub(crate) fn build<I, Words, Trees, S>(
    settings: &RunSettings,
    registered: &crate::languages::Registered<I, Words, Trees>,
    pool: Pool<S>,
) -> Result<impl RowsUseCase, RowsError>
where
    I: Instruments,
    Words: ryo_language::Dictionaries<Instruments = I>,
    Trees: TreesServicePort,
    S: SchedulerOutboundPort + 'static,
{
    let ports = build_ports(settings, registered, pool)?;
    Ok(ryo_query::factory::new((ports, registered.kit.clone())).bind_rows())
}

/// Builds a fresh Rayon worker pool and wires one [`RowsUseCase`] for `query run`.
///
/// # Errors
///
/// Returns [`RowsError`] if named relation schemas conflict or the host memory budget cannot be
/// probed.
pub(crate) fn build_rows<I, Words, Trees>(
    settings: &RunSettings,
    registered: &crate::languages::Registered<I, Words, Trees>,
) -> Result<impl RowsUseCase, RowsError>
where
    I: Instruments,
    Words: ryo_language::Dictionaries<Instruments = I>,
    Trees: TreesServicePort,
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
