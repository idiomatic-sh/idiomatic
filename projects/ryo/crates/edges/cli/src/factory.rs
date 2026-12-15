//! Bind startup settings and the language and presentation factories for this executable.

use core::marker::PhantomData;
use ryo_engine::cross_file::interface::RuleBudgetServicePort;
use ryo_engine::selection::interface::SelectionServicePort as _;
use ryo_plan::{ArgumentsService, OperatorsService, ParsersService, TextOpsService};
use ryo_programs::selection::interface::SelectionServicePort as _;
use ryo_query::inbound::use_cases::query::interface::QueryFactoryServicePort as _;
use ryo_query::inbound::use_cases::rows::types::RowsEnv;
use ryo_query::inbound::use_cases::rows::types::RowsPorts;
use std::sync::Arc;

use instrumentation::Instruments;
use ryo_engine::{
    CrossFileEnv, CrossFileParts, CrossFileService, ProjectPopulation, ScanEnv, ScanParts,
    ScanService, ScreenParts, ScreenServicePort, ScreeningPassEnv, ScreeningPassService,
};
use ryo_language::{LanguageConnection, LanguagePortService, RootPath, SymbolTableService};
use ryo_operators::{
    CompareService, KernelsService, OperatorCatalogService, PrepareService, RunService,
    StopsService,
};
use ryo_operators::{
    prefix::interface::PrefixServicePort, worker::interface::WorkerServicePort as _,
};
use ryo_plan::lower::interface::LowerServicePort;
use ryo_plan::lower::types::LowerParts;
use ryo_plan::partition::service::PartitionService;
use ryo_plan::passes::service::PassesService;

use ryo_programs::bind::interface::BindServicePort;
use ryo_query::inbound::use_cases::rows::interface::RowsUseCase;
use ryo_query::{
    CacheOutboundPort, CorpusOutboundPort, LoadOutboundPort, MemoryBudget, MemoryOutboundPort,
    Message, PathGlobsOutboundPort, Port, ReadFailure, RefusalOutboundPort, RequestHosts,
    RowsError, SchedulerOutboundPort, SessionReportOutboundPort, SkippedDirectories, WorkersAsked,
};
use ryo_relations::{
    CatalogService, DescriptionService, TermsService, description::types::RelationName,
};
use ryo_ryoql::check::service::CheckEnv;
use ryo_ryoql::ryo_ql_syntax::service::RyoQlSyntaxEnv;
use ryo_ryoql::{CheckService, NamedRelationSchema, RyoQlSyntaxService};
use ryo_table::row_lookup::types::IndexSpare;
use ryo_table::table::interface::TableServicePort;
use ryo_table::table::types::{ColumnName, ShapeColumn};
use ryo_table::tables::interface::TablesServicePort;
use ryo_tree::trees::interface::TreesServicePort;

use crate::resources::query::run::connections::{
    CliHeadings, CliMissingContribution, CliOpeners, CliRefusal, FixedBudgetMemory, SharedCheck,
    SharedLanguage, SharedLower, SharedMemory, SharedScheduler, SharedScreen, SharedSyntax,
};

use crate::edge::QueryProject;
use crate::outcome::Outcome;
use crate::output::render::interface::Render;
use crate::resources;
use crate::resources::query::run::interface::RunCommandServicePort as _;
use crate::resources::query::validate::interface::ValidateCommandServicePort;
use crate::resources::query::{QueryCommand, run, validate};
use ryo_language::ProjectInputsServicePort as _;
use ryo_ryoql::ryo_ql_syntax::interface::Syntax;

/// Construct a reusable runner with the process directory, worker budget and caller’s recorder.
/// Parsing happens before language connection, so help and usage errors need no project services.
#[must_use = "run a command with the constructed runner"]
pub fn new<I>(
    here: RootPath,
    machine: ryo_query::WorkerCount,
    kit: I,
) -> impl resources::CliRunnerServicePort
where
    I: Instruments,
{
    let registry = crate::languages::LanguageRegistry::new(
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
    edge: crate::edge::Edge<I, R, Words, Trees>,
    command: QueryCommand,
) -> Outcome
where
    I: Instruments,
    R: Render,
    Words: ryo_language::Dictionaries<Instruments = I>,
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
    edge: crate::edge::Edge<I, R, Words, Trees>,
    arguments: run::interface::RunArguments,
) -> Outcome
where
    I: Instruments,
    R: Render,
    Words: ryo_language::Dictionaries<Instruments = I>,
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
    Words: ryo_language::Dictionaries<Instruments = I>,
    Trees: TreesServicePort,
{
    fn rows(&self, request: ryo_query::RunRequest) -> Result<ryo_query::RunReport, RowsError> {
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
    Words: ryo_language::Dictionaries<Instruments = I>,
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
type CliProjector<I> = ryo_relations::form::service::FormService<
    ryo_relations::cells::service::RowEncoder<I>,
    ryo_relations::row_writer::service::RowWriterService<I>,
    I,
>;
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
pub(crate) struct CliCheck<I, S>(PhantomData<fn() -> I>, PhantomData<fn() -> S>);

impl<I: Instruments, S: Syntax> CheckEnv for CliCheck<I, S> {
    type Conditions = ryo_ryoql::ConditionSitesService<Self::Instruments>;
    type ObservationInputs = ryo_ryoql::ObservationInputsService<Self::Instruments>;
    type Validation =
        ryo_ryoql::ValidationService<Self::Catalog, Self::Operators, Self::Instruments>;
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

impl<I: Instruments> ryo_plan::lower::interface::MergeSessionsServicePort
    for CliMergeSessionsService<I>
{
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

/// Track the selected worker types without storing or owning them.
type WorkerTypes<T> = PhantomData<fn() -> T>;

/// Static [`ScreeningPassEnv`] binding shared screen, symbol table, and kit `I`.
#[derive(Debug)]
pub(crate) struct CliPassEnv<Sc, I, Words, Trees, Table>(WorkerTypes<(Sc, I, Words, Trees, Table)>);

impl<
    I: Instruments,
    Words: ryo_language::Dictionaries<Instruments = I>,
    Trees: TreesServicePort,
    Table: TableServicePort + 'static,
    Sc: ScreenServicePort + 'static,
> ScreeningPassEnv for CliPassEnv<Sc, I, Words, Trees, Table>
{
    type Trees = Trees;
    type Table = Table;
    type Dictionaries = Words;
    type Screen = SharedScreen<Sc>;
    type Symbols = SymbolTableService;
    type Instruments = I;
}

/// Static [`ScanEnv`] binding all scan collaborators, stores, and openers.
#[derive(Debug)]
pub(crate) struct CliScanEnv<Sc, I, Words, Binder, Trees, Prefix, Table, Stores>(
    WorkerTypes<(I, Words, Binder, Trees, Prefix, Table, Stores)>,
    WorkerTypes<Sc>,
);

impl<
    I: Instruments,
    Words: ryo_language::Dictionaries<Instruments = I>,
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
    type ScreeningPass = ScreeningPassService<CliPassEnv<Sc, I, Words, Trees, Table>>;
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
    Words: ryo_language::Dictionaries<Instruments = I>,
    Trees: TreesServicePort,
    Prefix: PrefixServicePort,
    Stores: TablesServicePort + Clone + Send + 'static,
    B: RuleBudgetServicePort,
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
    type Run = CliRun<I, Words, Prefix>;
    type Locate = Trees::Locate;
    type Spread = Sp;
    type Budget = B;
    type Missing = CliMissingContribution<I, Co>;
    type Instruments = I;
}

/// Static [`RowsEnv`] binding every composed collaborator for `query run`.
struct CliRowsEnv<
    I,
    Words,
    L,
    Sc,
    Binder,
    Trees,
    Prefix,
    Table,
    Stores,
    B,
    S,
    Sp,
    Co,
    Ld,
    Pg,
    C,
    R,
    Rf,
    Mem,
> {
    /// Measuring kit marker.
    kit: WorkerTypes<(I, Words, Binder, Trees, Prefix, Table, Stores)>,
    /// Selected screen implementation.
    screen: WorkerTypes<Sc>,
    /// Lowering service used to derive headings.
    lower: PhantomData<fn() -> L>,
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

impl<
    I,
    Words,
    L: LowerServicePort + 'static,
    Sc: ScreenServicePort + 'static,
    Binder: BindServicePort + 'static,
    Trees,
    Prefix,
    Table,
    Stores,
    B,
    S,
    Sp,
    Co,
    Ld,
    Pg,
    C,
    R,
    Rf,
    Mem,
> RowsEnv
    for CliRowsEnv<
        I,
        Words,
        L,
        Sc,
        Binder,
        Trees,
        Prefix,
        Table,
        Stores,
        B,
        S,
        Sp,
        Co,
        Ld,
        Pg,
        C,
        R,
        Rf,
        Mem,
    >
where
    I: Instruments,
    Words: ryo_language::Dictionaries<Instruments = I>,
    Trees: TreesServicePort,
    Prefix: PrefixServicePort,
    Table: TableServicePort + 'static,
    Stores: TablesServicePort + Clone + Send + 'static,
    B: RuleBudgetServicePort,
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
    type CrossFile = CrossFileService<CliCrossFileEnv<I, Words, Trees, Prefix, Stores, B, Sp, Co>>;
    type Scan = ScanService<CliScanEnv<Sc, I, Words, Binder, Trees, Prefix, Table, Stores>>;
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

/// Use the same corpus for ordinary reads and missing cross-file contributions.
fn open_corpus<I>(root: RootPath, skipped: SkippedDirectories, kit: I) -> impl CorpusOutboundPort
where
    I: Instruments,
{
    ryo_query::outbound::corpus::factory::ignore(root, Vec::new(), skipped, kit)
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
    Words: ryo_language::Dictionaries<Instruments = I>,
    Trees: TreesServicePort,
    S: SchedulerOutboundPort + 'static,
{
    let registered = &edge.registered;
    let kit = registered.kit.clone();
    let named = collect_named_declarations(&registered.languages.0)
        .map_err(|reason| RowsError::Query { reason })?;
    let memory_port = ryo_query::outbound::memory::factory::sysinfo(memory, kit.clone());
    let budget = memory_port.budget().map_err(|err| RowsError::Io {
        what: Port::Memory,
        reason: ReadFailure::from(err.to_string()),
    })?;
    let live_memory = SharedMemory(Arc::new(memory_port));
    let resident_budget =
        ryo_query::factory::new((live_memory.clone(), budget, kit.clone())).budget();
    let fixed_memory = FixedBudgetMemory {
        inner: live_memory,
        captured: budget,
    };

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
    let cross_file =
        CrossFileService::<CliCrossFileEnv<I, Words, Trees, _, _, _, _, _>>::new(CrossFileParts {
            populations: ryo_engine::ProjectPopulationFactory::default(),
            language: language.clone(),
            stores,
            catalog: CatalogService,
            description: DescriptionService,
            operators: compiler.operators,
            symbols: SymbolTableService,
            run: compiler.run,
            locate,
            spread: ryo_query::factory::new((shared_scheduler.clone(), kit.clone())).spread(),
            budget: resident_budget,
            missing: CliMissingContribution {
                skipped: edge.skipped.clone(),
                kit: kit.clone(),
                open_corpus,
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
        RowsPorts::<CliRowsEnv<I, Words, _, _, _, Trees, _, _, _, _, S, _, _, _, _, _, _, _, _>> {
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
            memory: fixed_memory,
            headings,
        },
    )
}

/// Bind query serialization to this invocation's framing, cell codec and instruments.
pub(crate) fn report_writer<I>(
    document: crate::output::render::types::Document,
    kit: I,
) -> impl crate::output::render::interface::ReportWriter
where
    I: Instruments,
{
    crate::output::RowWriter::new(ryo_relations::CellsService, document, kit)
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
        ryo_ryoql::ConditionSitesService::new(kit.clone()),
        ryo_ryoql::ObservationInputsService::new(kit.clone()),
        ryo_ryoql::ValidationService::new(CatalogService, operators, kit.clone()),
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
            let arguments = ArgumentsService::new(kit.clone());
            let parsers = ParsersService::new(arguments.clone(), kit.clone());
            let text = TextOpsService::new(arguments.clone(), parsers.clone(), kit.clone());
            let calls = OperatorsService::new(arguments.clone(), parsers, text, kit.clone());
            ryo_plan::ExpansionService::new(
                CatalogService,
                operators,
                arguments,
                calls,
                kit.clone(),
            )
        },
        kind_check: ryo_plan::KindCheckService::new(CatalogService, compare, kit.clone()),
        typing: ryo_plan::factory::new((
            ryo_relations::factory::new(kit.clone()),
            ryo_plan::factory::new(kit.clone()).sessions(),
        ))
        .typing(),
        passes: PassesService::new(kit.clone()),
        partition: PartitionService::new(kit.clone()),
        instruments: kit,
    })
    .lower()
}

/// Bind the selected languages and render adapter to a standalone validation command.
pub(crate) fn validation<I>(
    languages: ryo_language::Languages,
    kit: I,
    output: impl Render,
) -> impl ValidateCommandServicePort
where
    I: Instruments,
{
    let operators = OperatorCatalogService::new(ryo_operators::OperatorItems::all(), kit.clone());
    let check = checker(syntax(kit.clone()), operators.clone(), kit.clone());
    let compare = CompareService::new(ryo_operators::FunctionItems::all(), kit.clone());
    let lower = lower(operators.clone(), compare, kit.clone());
    let language = LanguagePortService::new(languages, kit.clone());
    let validator = ryo_validate::factory::new(check, lower, language, kit.clone());
    validate::composition::build(validator, operators, kit, output)
}

/// Shared inputs passed to [`scanner`].
struct ScanDependencies<I, Words, L, Trees, Prefix, Table, Stores>
where
    I: Instruments,
    Words: ryo_language::Dictionaries<Instruments = I>,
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

/// Composes the per-file [`ScanService`] from shared lower, prepare, compare, and operator tools.
fn scanner<I, Words, L, Trees, Prefix, Table, Stores>(
    inputs: ScanDependencies<I, Words, L, Trees, Prefix, Table, Stores>,
    registered: &crate::languages::Registered<I, Words, Trees>,
) -> ScanService<
    CliScanEnv<
        impl ScreenServicePort + 'static + use<I, Words, L, Trees, Prefix, Table, Stores>,
        I,
        Words,
        impl BindServicePort + 'static + use<I, Words, L, Trees, Prefix, Table, Stores>,
        Trees,
        Prefix,
        Table,
        Stores,
    >,
>
where
    L: LowerServicePort + 'static,
    I: Instruments,
    Words: ryo_language::Dictionaries<Instruments = I>,
    Trees: TreesServicePort,
    Prefix: PrefixServicePort,
    Table: TableServicePort + 'static,
    Stores: TablesServicePort + Clone + Send + 'static,
{
    let kit = &registered.kit;
    let bind = ryo_programs::factory::new(ryo_programs::selection::types::BindParts {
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
            price: ryo_engine::factory::new(ryo_engine::screen::types::CostInputs {
                compactor: ryo_engine::factory::new(kit.clone()).compact(),
                price: ryo_table::table::types::Count::from,
                instruments: kit.clone(),
            })
            .cost(),
            clauses: ryo_engine::factory::new(kit.clone()).clauses(),
            witness_run: ryo_engine::factory::new(ryo_engine::selection::types::WitnessRunInputs {
                guards: ryo_engine::factory::new(kit.clone()).probe(),
                instruments: kit.clone(),
            })
            .witness_run(),
            compare: inputs.compare,
            exact: ryo_engine::factory::new(ryo_engine::screen::types::ExactInputs {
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
    let pass = ScreeningPassService::<CliPassEnv<_, I, Words, Trees, Table>>::new(
        screen.clone(),
        SymbolTableService,
        registered.dictionaries.clone(),
        inputs.table.clone(),
        &registered.trees,
        kit.clone(),
    );
    ScanService::<CliScanEnv<_, I, Words, _, Trees, Prefix, Table, Stores>>::new(ScanParts {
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

/// Shared checker bound to the same reader as the program loader.
type QueryCheck<I> =
    SharedCheck<CheckService<CliCheck<I, SharedSyntax<RyoQlSyntaxService<CliSyntax<I>>>>>>;

/// Shared compiler/operator tools reused by `load`, `validate`, `headings`, `scan`, and `cross_file`.
struct QueryCompiler<I, Words, L, Prefix, Load>
where
    I: Instruments,
    Words: ryo_language::Dictionaries<Instruments = I>,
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
    registered: &crate::languages::Registered<I, Words, Trees>,
) -> QueryCompiler<
    I,
    Words,
    impl LowerServicePort + use<I, Words, Trees>,
    impl PrefixServicePort + use<I, Words, Trees>,
    impl LoadOutboundPort + use<I, Words, Trees>,
>
where
    I: Instruments,
    Words: ryo_language::Dictionaries<Instruments = I>,
    Trees: TreesServicePort,
{
    let kit = registered.kit.clone();
    let dictionaries = &registered.dictionaries;
    let prefix =
        ryo_operators::factory::new(kit.clone(), registered.trees.lookup().clone()).prefix();
    let syntax = SharedSyntax(Arc::new(syntax(kit.clone())));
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

    let loader = ryo_programs::factory::new(ryo_programs::selection::types::LoadParts {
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
