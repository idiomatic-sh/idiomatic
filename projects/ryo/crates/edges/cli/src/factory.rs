//! Bind startup settings and the language and presentation factories for this executable.
use crate::edge::{Edge, QueryProject};
use crate::languages::{LanguageRegistry, Registered};
use crate::outcome::Outcome;
use crate::output::RowWriter;
use crate::output::render::interface::{Render, ReportWriter};
use crate::output::render::types::Document;
use crate::resources;
use crate::resources::CliRunnerServicePort;
use crate::resources::query::run::connections::{
    CliHeadings, CliMissingContribution, CliOpeners, CliRefusal, FixedBudgetMemory, SharedCheck,
    SharedLanguage, SharedLower, SharedMemory, SharedScheduler, SharedScreen, SharedSyntax,
};
use crate::resources::query::run::interface::{RunArguments, RunCommandServicePort as _};
use crate::resources::query::validate::interface::ValidateCommandServicePort;
use crate::resources::query::{QueryCommand, run, validate};
use core::marker::PhantomData;
use instrumentation::Instruments;
use ryo_engine::completeness::types::CompletenessInputs;
use ryo_engine::cross_file::interface::RuleBudgetServicePort;
use ryo_engine::screen::types::{CostInputs, ExactInputs};
use ryo_engine::selection::interface::SelectionServicePort as _;
use ryo_engine::selection::types::WitnessRunInputs;
use ryo_engine::{
    CompletenessParts, CrossFileEnv, CrossFileParts, CrossFileServicePort, CrossFileSpread,
    PopulationParts, ProjectPopulation, ProjectSourceParts, ScanEnv, ScanParts, ScanServicePort,
    ScreenParts, ScreenServicePort, ScreeningPassInputs,
};
use ryo_language::{
    Dictionaries, LanguageConnection, LanguagePortService, Languages,
    ProjectInputsServicePort as _, RootPath, SymbolTableService,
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
use ryo_programs::bind::interface::BindServicePort;
use ryo_programs::selection::interface::SelectionServicePort as _;
use ryo_programs::selection::types::{BindParts, LoadParts};
use ryo_query::inbound::use_cases::query::interface::QueryFactoryServicePort as _;
use ryo_query::inbound::use_cases::rows::interface::RowsUseCase;
use ryo_query::inbound::use_cases::rows::types::{RowsEnv, RowsPorts};
use ryo_query::{
    CacheOutboundPort, CorpusOutboundPort, LoadOutboundPort, MemoryBudget, MemoryOutboundPort,
    Message, PathGlobsOutboundPort, Port, ReadFailure, RefusalOutboundPort, RequestHosts,
    RowsError, RunReport, RunRequest, SchedulerOutboundPort, SessionReportOutboundPort,
    SkippedDirectories, WorkerCount, WorkersAsked,
};
use ryo_relations::cells::service::RowEncoder;
use ryo_relations::description::types::RelationName;
use ryo_relations::form::service::FormService;
use ryo_relations::row_writer::service::RowWriterService;
use ryo_relations::{CatalogService, CellsService, DescriptionService, TermsService};
use ryo_ryoql::check::service::CheckEnv;
use ryo_ryoql::ryo_ql_syntax::interface::Syntax;
use ryo_ryoql::ryo_ql_syntax::service::RyoQlSyntaxEnv;
use ryo_ryoql::{
    CheckService, ConditionSitesService, NamedRelationSchema, ObservationInputsService,
    ProgramIdentityService, ProgramLineService, ProgramTextService, QuerySyntaxService,
    QueryTokensService, RyoQlSyntaxService, ValidationService,
};
use ryo_table::row_lookup::types::IndexSpare;
use ryo_table::table::interface::TableServicePort;
use ryo_table::table::types::{ColumnName, Count, ShapeColumn};
use ryo_table::tables::interface::TablesServicePort;
use ryo_tree::trees::interface::TreesServicePort;
use std::sync::Arc;

/// Construct a reusable runner with the process directory, worker budget and caller’s recorder.
/// Parsing happens before language connection, so help and usage errors need no project services.
#[must_use = "run a command with the constructed runner"]
pub fn new<I>(here: RootPath, machine: WorkerCount, kit: I) -> impl CliRunnerServicePort
where
    I: Instruments,
{
    let registry = LanguageRegistry::new(
        kit.clone(),
        |kit| ryo_language::factory::new(kit).files(),
        |kit| ryo_language::factory::new(kit).context(),
    );
    resources::factory::new(
        kit,
        here,
        machine,
        move || registry.clone().connect(),
        crate::output::render::factory::render,
        dispatch_query,
    )
}

/// Select only the operation that the parsed command requested.
pub(crate) fn dispatch_query<I, R, Words, Trees>(
    edge: Edge<I, R, Words, Trees>,
    command: QueryCommand,
) -> Outcome
where
    I: Instruments,
    R: Render,
    Words: Dictionaries<Instruments = I>,
    Trees: TreesServicePort,
{
    match command {
        QueryCommand::Run(arguments) => run_query(edge, arguments),
        QueryCommand::Validate(arguments) => {
            validation(edge.project.registered.languages, edge.kit, edge.render).run(arguments)
        }
    }
}

/// Bind the command so it rejects blank text before opening workers.
pub(crate) fn run_query<I, R, Words, Trees>(
    edge: Edge<I, R, Words, Trees>,
    arguments: RunArguments,
) -> Outcome
where
    I: Instruments,
    R: Render,
    Words: Dictionaries<Instruments = I>,
    Trees: TreesServicePort,
{
    let options = arguments.select();
    let start = edge.project.start.clone();
    let operation = CliRowsUseCaseImpl {
        project: edge.project,
        memory: options.memory,
    };
    run::composition::build(
        operation,
        report_writer(edge.render.document(), edge.kit.clone()),
        edge.render,
        start,
        edge.kit,
    )
    .run(options.input)
}

/// Open workers only once the command has accepted the query text.
struct CliRowsUseCaseImpl<I, Words, Trees> {
    /// Registered providers and process settings.
    project: QueryProject<I, Words, Trees>,
    /// Memory ceiling chosen by the caller.
    memory: MemoryBudget,
}

impl<I, Words, Trees> RowsUseCase for CliRowsUseCaseImpl<I, Words, Trees>
where
    I: Instruments,
    Words: Dictionaries<Instruments = I>,
    Trees: TreesServicePort,
{
    fn rows(&self, request: RunRequest) -> Result<RunReport, RowsError> {
        rows(&self.project, self.memory)?.rows(request)
    }
}

/// Use the same scheduler for reading files and spreading cross-file jobs.
pub(crate) fn rows<I, Words, Trees>(
    edge: &QueryProject<I, Words, Trees>,
    memory: MemoryBudget,
) -> Result<impl RowsUseCase + use<I, Words, Trees>, RowsError>
where
    I: Instruments,
    Words: Dictionaries<Instruments = I>,
    Trees: TreesServicePort,
{
    let scheduler = Arc::new(ryo_query::outbound::scheduler::factory::rayon(
        WorkersAsked::from(u32::from(edge.machine).max(1_u32)),
        edge.registered.kit.clone(),
    ));
    let ports = query_ports(edge, memory, scheduler)?;
    Ok(ryo_query::factory::new((ports, edge.registered.kit.clone())).bind_rows())
}

/// Project rows and report partials through the same worker kit.
type CliProjector<I> = FormService<RowEncoder<I>, RowWriterService<I>, I>;
/// Concrete project population shared between scan and cross-file services.
type CliProjectPopulation<I, Words, Stores> =
    ProjectPopulation<Stores, I, SymbolTableService, CliProjector<I>, Words>;
/// Concrete operator runner shared by scan and cross-file services.
type CliRun<I, Words, Prefix> =
    RunService<KernelsService<CompareService<I>, I, Words>, StopsService<I, Prefix>, I>;
/// Concrete operator preparer shared by load and bind services.
type CliPrepare<I, Words> = PrepareService<KernelsService<CompareService<I>, I, Words>, I, Words>;

/// Static [`RyoQlSyntaxEnv`] binding the CLI's injected kit `I`.
#[derive(Debug)]
pub(crate) struct CliSyntax<I>(PhantomData<fn() -> I>);

impl<I: Instruments> RyoQlSyntaxEnv for CliSyntax<I> {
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

/// Static [`CheckEnv`] binding shared syntax, relation catalog, operator catalog, and kit `I`.
#[derive(Debug)]
pub(crate) struct CliCheck<I, S>(PhantomData<fn() -> I>, PhantomData<fn() -> S>);

impl<I: Instruments, S: Syntax> CheckEnv for CliCheck<I, S> {
    type Conditions = ConditionSitesService<Self::Instruments>;
    type ObservationInputs = ObservationInputsService<Self::Instruments>;
    type Validation = ValidationService<Self::Catalog, Self::Operators, Self::Instruments>;
    type Syntax = S;
    type Catalog = CatalogService;
    type Operators = OperatorCatalogService<I>;
    type Instruments = I;
}

/// Static merge session binding plan lowering collaborators and kit `I`.
#[derive(Debug)]
pub(crate) struct CliMergeSessionsService<I> {
    /// Source of relation descriptions.
    catalog: CatalogService,
    /// Operators available for logical merging.
    operators: OperatorCatalogService<I>,
    /// Recorder for merge and normalization.
    instruments: I,
}

impl<I: Instruments> MergeSessionsServicePort for CliMergeSessionsService<I> {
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

/// Track the selected worker types without storing or owning them.
type WorkerTypes<T> = PhantomData<fn() -> T>;

/// Static [`ScanEnv`] binding all scan collaborators, stores, and openers.
#[derive(Debug)]
pub(crate) struct CliScanEnv<Sc, I, Words, Binder, Trees, Prefix, Table, Stores>(
    WorkerTypes<(I, Words, Binder, Trees, Prefix, Table, Stores)>,
    WorkerTypes<Sc>,
);

impl<
    I: Instruments,
    Words: Dictionaries<Instruments = I>,
    Trees: TreesServicePort,
    Prefix: PrefixServicePort,
    Table: TableServicePort + 'static,
    Stores: TablesServicePort + Clone + Send + 'static,
    Sc: ScreenServicePort + 'static,
    Binder: BindServicePort + 'static,
> ScanEnv for CliScanEnv<Sc, I, Words, Binder, Trees, Prefix, Table, Stores>
{
    type Dictionaries = Words;
    type Table = Table;
    type Trees = Trees;
    type Host = RequestHosts;
    type Project = CliProjectPopulation<I, Words, Stores>;
    type Stores = Stores;
    type Locate = Trees::Locate;
    type Openers = CliOpeners<LanguagePortService<I>>;
    type Run = CliRun<I, Words, Prefix>;
    type Bind = Binder;
    type PrepareScreens = SharedScreen<Sc>;
    type Catalog = CatalogService;
    type Terms = TermsService;
    type Operators = OperatorCatalogService<I>;
    type Symbols = SymbolTableService;
    type Instruments = I;
}

/// Static [`CrossFileEnv`] parameterized over kit `I`, budget `B`, spread `Sp`, and
/// missing-contribution corpus `Co`.
struct CliCrossFileEnv<I, Words, Trees, Prefix, Stores, B, Sp, Co> {
    /// Measuring kit marker.
    kit: WorkerTypes<(I, Words, Trees, Prefix, Stores)>,
    /// Per-rule resident budget marker.
    budget: PhantomData<fn() -> B>,
    /// Cross-file spread marker.
    spread: PhantomData<fn() -> Sp>,
    /// Missing-contribution disk corpus marker.
    corpus: PhantomData<fn() -> Co>,
}

impl<I, Words, Trees, Prefix, Stores, B, Sp, Co> CrossFileEnv
    for CliCrossFileEnv<I, Words, Trees, Prefix, Stores, B, Sp, Co>
where
    I: Instruments,
    Words: Dictionaries<Instruments = I>,
    Trees: TreesServicePort,
    Prefix: PrefixServicePort,
    Stores: TablesServicePort + Clone + Send + 'static,
    B: RuleBudgetServicePort,
    Sp: CrossFileSpread<Stores::Store>,
    Co: CorpusOutboundPort,
{
    type Dictionaries = Words;
    type Trees = Trees;
    type Host = RequestHosts;
    type Language = SharedLanguage<LanguagePortService<I>>;
    type Stores = Stores;
    type Catalog = CatalogService;
    type Operators = OperatorCatalogService<I>;
    type Symbols = SymbolTableService;
    type Projector = CliProjector<Self::Instruments>;
    type Run = CliRun<I, Words, Prefix>;
    type Locate = Trees::Locate;
    type Spread = Sp;
    type Budget = B;
    type Missing = CliMissingContribution<I, Co>;
    type Instruments = I;
}

/// Static [`RowsEnv`] binding every composed collaborator for `query run`.
struct CliRowsEnv<I, Words, L, Scanner, Stores, Coordinator, S, Co, Ld, Pg, C, R, Rf, Mem> {
    /// Measuring kit marker.
    kit: WorkerTypes<(I, Words, Stores)>,
    /// Selected scanner.
    scan: WorkerTypes<Scanner>,
    /// Lowering service used to derive headings.
    lower: PhantomData<fn() -> L>,
    /// Coordinator marker.
    coordinator: PhantomData<fn() -> Coordinator>,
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

impl<
    I,
    Words,
    L: LowerServicePort + 'static,
    Scanner: ScanServicePort<
            Host = RequestHosts,
            Store = Stores::Store,
            Project = CliProjectPopulation<I, Words, Stores>,
            Instruments = I,
        >,
    Stores,
    Coordinator,
    S,
    Co,
    Ld,
    Pg,
    C,
    R,
    Rf,
    Mem,
> RowsEnv for CliRowsEnv<I, Words, L, Scanner, Stores, Coordinator, S, Co, Ld, Pg, C, R, Rf, Mem>
where
    I: Instruments,
    Words: Dictionaries<Instruments = I>,
    Stores: TablesServicePort + Clone + Send + 'static,
    Coordinator: CrossFileServicePort<
            Host = RequestHosts,
            Instruments = I,
            Stores = Stores,
            Store = Stores::Store,
            Symbols = SymbolTableService,
            Projector = CliProjector<I>,
            Dictionaries = Words,
        >,
    S: SchedulerOutboundPort,
    Co: CorpusOutboundPort,
    Ld: LoadOutboundPort,
    Pg: PathGlobsOutboundPort,
    C: CacheOutboundPort,
    R: SessionReportOutboundPort,
    Rf: RefusalOutboundPort,
    Mem: MemoryOutboundPort,
{
    type CrossFile = Coordinator;
    type Scan = Scanner;
    type Language = SharedLanguage<LanguagePortService<I>>;
    type Load = Ld;
    type Corpus = Co;
    type PathGlobs = Pg;
    type Cache = C;
    type SessionReport = R;
    type Refusal = Rf;
    type Scheduler = SharedScheduler<S>;
    type Memory = Mem;
    type Headings = CliHeadings<QueryCheck<I>, SharedLower<L>>;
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

/// Bind the run command's document reader to its recorder.
pub(crate) fn syntax<I>(kit: I) -> RyoQlSyntaxService<CliSyntax<I>>
where
    I: Instruments,
{
    RyoQlSyntaxService::<CliSyntax<I>>::new(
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

/// Use the same corpus for ordinary reads and missing cross-file contributions.
fn open_corpus<I>(root: RootPath, skipped: SkippedDirectories, kit: I) -> impl CorpusOutboundPort
where
    I: Instruments,
{
    ryo_query::outbound::corpus::factory::ignore(root, Vec::new(), skipped, kit)
}

/// Capture one budget for both admission and the cross-file resident guard.
fn capture_budget<M>(memory_port: M) -> Result<FixedBudgetMemory<SharedMemory<M>>, RowsError>
where
    M: MemoryOutboundPort,
{
    let budget = memory_port.budget().map_err(|err| RowsError::Io {
        what: Port::Memory,
        reason: ReadFailure::from(err.to_string()),
    })?;
    Ok(FixedBudgetMemory {
        inner: SharedMemory(Arc::new(memory_port)),
        captured: budget,
    })
}

/// Wire a query using the supplied project, memory limit and shared scheduler.
pub(crate) fn query_ports<I, Words, Trees, S>(
    edge: &QueryProject<I, Words, Trees>,
    memory: MemoryBudget,
    scheduler: Arc<S>,
) -> Result<
    RowsPorts<
        impl RowsEnv<Instruments = I, Scheduler = SharedScheduler<S>> + use<I, Words, Trees, S>,
    >,
    RowsError,
>
where
    I: Instruments,
    Words: Dictionaries<Instruments = I>,
    Trees: TreesServicePort,
    S: SchedulerOutboundPort + 'static,
{
    let registered = &edge.registered;
    let kit = registered.kit.clone();
    let named = collect_named_declarations(&registered.languages.0)
        .map_err(|reason| RowsError::Query { reason })?;
    let memory_port = ryo_query::outbound::memory::factory::sysinfo(memory, kit.clone());
    let fixed = capture_budget(memory_port)?;
    let guard = (fixed.inner.clone(), fixed.captured, kit.clone());
    let resident_budget = ryo_query::factory::new(guard).budget();

    let languages = registered.languages.clone();
    let language = SharedLanguage(Arc::new(LanguagePortService::new(languages, kit.clone())));
    let compiler = query_compiler(registered);
    let validator = ryo_validate::factory::new(
        compiler.check.clone(),
        compiler.lower.clone(),
        language.clone(),
        kit.clone(),
    );
    let headings = CliHeadings {
        check: compiler.check,
        lower: compiler.lower.clone(),
        named,
    };

    let table = ryo_table::factory::new(kit.clone(), IndexSpare::default());
    let stores = ryo_store::factory::new(
        ryo_column_pool::factory::new(kit.clone()),
        table.clone().row_key(),
        table.clone().row_lookup(),
        table.clone(),
        kit.clone(),
    );
    let locate = registered.trees.locate();
    let scan = scanner(
        ScanDependencies {
            port: Arc::clone(&language.0),
            lower: compiler.lower,
            prepare: compiler.prepare,
            run: compiler.run.clone(),
            table,
            stores: stores.clone(),
            compare: compiler.compare,
            operators: compiler.operators.clone(),
            locate: locate.clone(),
        },
        registered,
    );
    let shared_scheduler = SharedScheduler(scheduler);
    let sources = ProjectSourceParts {
        language: Arc::new(language.clone()),
        stores: Arc::new(stores),
        catalog: Arc::new(CatalogService),
        symbols: Arc::new(SymbolTableService),
        dictionaries: registered.dictionaries.clone(),
        instruments: kit.clone(),
    };
    let coordinator = CrossFileParts::<CliCrossFileEnv<I, Words, Trees, _, _, _, _, _>, _, _> {
        completeness: CompletenessParts {
            runner: compiler.run,
            operators: compiler.operators,
            classifier: ryo_engine::factory::new(CompletenessInputs {
                instruments: kit.clone(),
            })
            .completeness(),
        },
        locate,
        spread: ryo_query::factory::new((shared_scheduler.clone(), kit.clone())).spread(),
        budget: resident_budget,
        missing: CliMissingContribution {
            skipped: edge.skipped.clone(),
            kit: kit.clone(),
            open_corpus,
        },
        trees: registered.trees.clone(),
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
    let cross_file = ryo_engine::factory::new(coordinator).cross_file();

    Ok(
        RowsPorts::<CliRowsEnv<I, Words, _, _, _, _, S, _, _, _, _, _, _, _>> {
            scan,
            cross_file,
            language,
            load: compiler.load,
            corpus: open_corpus(edge.start.clone(), edge.skipped.clone(), kit.clone()),
            path_globs: ryo_query::outbound::path_globs::factory::globset(kit.clone()),
            cache: ryo_query::outbound::cache::factory::discard(kit.clone()),
            session_report: ryo_query::outbound::session_report::factory::off(kit),
            refusal: CliRefusal::new(validator),
            scheduler: shared_scheduler,
            memory: fixed,
            headings,
        },
    )
}

/// Bind query serialization to this invocation's framing, cell codec and instruments.
pub(crate) fn report_writer<I>(document: Document, kit: I) -> impl ReportWriter
where
    I: Instruments,
{
    RowWriter::new(CellsService, document, kit)
}

/// Select the checker for the caller’s source reader and operators.
fn checker<I, S>(
    syntax: S,
    operators: OperatorCatalogService<I>,
    kit: I,
) -> CheckService<CliCheck<I, S>>
where
    I: Instruments,
    S: Syntax,
{
    CheckService::<CliCheck<I, S>>::new(
        syntax,
        CatalogService,
        operators.clone(),
        ConditionSitesService::new(kit.clone()),
        ObservationInputsService::new(kit.clone()),
        ValidationService::new(CatalogService, operators, kit.clone()),
        kit,
    )
}

/// Select the same lowering stages for execution and standalone validation.
fn lower<I>(
    operators: OperatorCatalogService<I>,
    compare: CompareService<I>,
    kit: I,
) -> impl LowerServicePort
where
    I: Instruments,
{
    ryo_plan::factory::new(LowerParts {
        sessions: CliMergeSessionsService {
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
            ryo_plan::factory::new((CatalogService, operators, arguments, calls, kit.clone()))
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

/// Bind the selected languages and render adapter to a standalone validation command.
pub(crate) fn validation<I>(
    languages: Languages,
    kit: I,
    output: impl Render,
) -> impl ValidateCommandServicePort
where
    I: Instruments,
{
    let operators = OperatorCatalogService::new(OperatorItems::all(), kit.clone());
    let check = checker(syntax(kit.clone()), operators.clone(), kit.clone());
    let compare = CompareService::new(FunctionItems::all(), kit.clone());
    let lower = lower(operators.clone(), compare, kit.clone());
    let language = LanguagePortService::new(languages, kit.clone());
    let validator = ryo_validate::factory::new(check, lower, language, kit.clone());
    validate::composition::build(validator, operators, kit, output)
}

/// Shared inputs passed to [`scanner`].
struct ScanDependencies<I, Words, L, Trees, Prefix, Table, Stores>
where
    I: Instruments,
    Words: Dictionaries<Instruments = I>,
    Trees: TreesServicePort,
    Prefix: PrefixServicePort,
    Table: TableServicePort + 'static,
    Stores: TablesServicePort + Clone + Send + 'static,
{
    /// Language port shared by openers and cross-file execution.
    port: Arc<LanguagePortService<I>>,
    /// Shared plan lowerer.
    lower: SharedLower<L>,
    /// Prepared operator builder.
    prepare: CliPrepare<I, Words>,
    /// Operator runner.
    run: CliRun<I, Words, Prefix>,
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

/// Composes the per-file [`ScanServicePort`] from shared lower, prepare, compare, and operator tools.
fn scanner<I, Words, L, Trees, Prefix, Table, Stores>(
    inputs: ScanDependencies<I, Words, L, Trees, Prefix, Table, Stores>,
    registered: &Registered<I, Words, Trees>,
) -> impl ScanServicePort<
    Host = RequestHosts,
    Project = CliProjectPopulation<I, Words, Stores>,
    Store = Stores::Store,
    Instruments = I,
> + use<I, Words, L, Trees, Prefix, Table, Stores>
where
    L: LowerServicePort + 'static,
    I: Instruments,
    Words: Dictionaries<Instruments = I>,
    Trees: TreesServicePort,
    Prefix: PrefixServicePort,
    Table: TableServicePort + 'static,
    Stores: TablesServicePort + Clone + Send + 'static,
{
    let kit = &registered.kit;
    let bind = ryo_programs::factory::new(BindParts {
        lower: inputs.lower,
        prepare: inputs.prepare,
        catalog: CatalogService,
        dictionaries: registered.dictionaries.clone(),
        instruments: kit.clone(),
    })
    .binder();
    let screen = SharedScreen(Arc::new(
        ryo_engine::factory::new(ScreenParts {
            dictionaries: registered.dictionaries.clone(),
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
            compare: inputs.compare,
            exact: ryo_engine::factory::new(ExactInputs {
                catalog: CatalogService,
                operators: inputs.operators.clone(),
                instruments: kit.clone(),
            })
            .exact(),
            description: DescriptionService,
            instruments: kit.clone(),
        })
        .screen(),
    ));
    let pass = ryo_engine::factory::new(ScreeningPassInputs {
        screen: screen.clone(),
        symbols: SymbolTableService,
        dictionaries: registered.dictionaries.clone(),
        table: inputs.table.clone(),
        lookup: registered.trees.lookup().clone(),
        instruments: kit.clone(),
    })
    .screening_pass();
    ryo_engine::factory::new(ScanParts::<
        CliScanEnv<_, I, Words, _, Trees, Prefix, Table, Stores>,
        _,
        _,
    > {
        pass,
        completeness: CompletenessParts {
            runner: inputs.run,
            operators: inputs.operators,
            classifier: ryo_engine::factory::new(CompletenessInputs {
                instruments: kit.clone(),
            })
            .completeness(),
        },
        stores: inputs.stores,
        bind,
        prepare_screens: screen,
        locate: inputs.locate,
        catalog: CatalogService,
        terms: TermsService,
        symbols: SymbolTableService,
        openers: CliOpeners {
            registered: inputs.port,
        },
        table: inputs.table,
        dictionaries: registered.dictionaries.clone(),
        trees: registered.trees.clone(),
        instruments: kit.clone(),
    })
    .scan()
}

/// Shared checker bound to the same reader as the program loader.
type QueryCheck<I> =
    SharedCheck<CheckService<CliCheck<I, SharedSyntax<RyoQlSyntaxService<CliSyntax<I>>>>>>;

/// Shared compiler/operator tools reused by `load`, `validate`, `headings`, `scan`, and `cross_file`.
struct QueryCompiler<I, Words, L, Prefix, Load>
where
    I: Instruments,
    Words: Dictionaries<Instruments = I>,
{
    /// Program loader bound to the same syntax and lowering choices.
    load: Load,
    /// Shared RyoQL check service.
    check: QueryCheck<I>,
    /// Shared plan lowerer.
    lower: SharedLower<L>,
    /// Value comparator.
    compare: CompareService<I>,
    /// Operator catalog.
    operators: OperatorCatalogService<I>,
    /// Operator runner.
    run: CliRun<I, Words, Prefix>,
    /// Prepared operator builder.
    prepare: CliPrepare<I, Words>,
}

/// Bind one compiler for loading, checking, scanning and cross-file execution.
fn query_compiler<I, Words, Trees>(
    registered: &Registered<I, Words, Trees>,
) -> QueryCompiler<
    I,
    Words,
    impl LowerServicePort + use<I, Words, Trees>,
    impl PrefixServicePort + use<I, Words, Trees>,
    impl LoadOutboundPort + use<I, Words, Trees>,
>
where
    I: Instruments,
    Words: Dictionaries<Instruments = I>,
    Trees: TreesServicePort,
{
    let kit = registered.kit.clone();
    let dictionaries = &registered.dictionaries;
    let prefix =
        ryo_operators::factory::new(kit.clone(), registered.trees.lookup().clone()).prefix();
    let syntax = SharedSyntax(Arc::new(syntax(kit.clone())));
    let operator_items = OperatorItems::all();
    let function_items = FunctionItems::all();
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
        StopsService::new(function_items, prefix, kit.clone()),
        kit.clone(),
    );
    let prepare = PrepareService::new(kernels, dictionaries.clone(), kit.clone());
    let lower = SharedLower(Arc::new(lower(
        operators.clone(),
        compare.clone(),
        kit.clone(),
    )));
    let check = SharedCheck(Arc::new(checker(
        syntax.clone(),
        operators.clone(),
        kit.clone(),
    )));

    let loader = ryo_programs::factory::new(LoadParts {
        parse: ryo_ryoql::factory::new(syntax, kit.clone()),
        lower: lower.clone(),
        prepare: prepare.clone(),
        terms: TermsService,
        catalog: CatalogService,
        dictionaries: registered.dictionaries.clone(),
        instruments: kit.clone(),
    })
    .loader();
    let load = ryo_query::outbound::load::factory::programs(loader, kit);
    QueryCompiler {
        load,
        check,
        lower,
        compare,
        operators,
        run,
        prepare,
    }
}
