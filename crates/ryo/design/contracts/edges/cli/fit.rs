// Compile probes of edges/cli: the `query run` and `query validate` compositions written against the listings they
// compose, the entry the tools package calls, and the private shapes (mirrored) the command line moves its code into.
use std::marker::PhantomData;
use std::sync::{Arc, Mutex, PoisonError};

use ryo_language::LanguagePort;
use ryo_lint::inbound::use_cases::rows::interface::RowsUseCase;
use ryo_measure::instruments::interface::Instruments;
use ryo_validate::inbound::use_cases::validate::interface::ValidateUseCase;

/// The kernel set both runs hold: the comparisons inside, the kit beside them (ledger L66).
type CliKernels<I> = ryo_operators::kernels::service::KernelsService<
    ryo_operators::compare::service::CompareService<I>,
    I,
>;
/// The operators' run the scan and the cross-file use case each hold.
type CliRun<I> = ryo_operators::run::service::RunService<
    CliKernels<I>,
    ryo_operators::stops::service::StopsService<I>,
    I,
>;
/// The store factory: one `Stores`, cloned to the scan and the population, moved into the cross-file use case.
type CliStores<I> =
    ryo_store::Stores<ryo_store::domain::column_pool::service::ColumnPoolService, I>;
/// The screen use case the screening pass holds.
type CliScreen<I> = ryo_screen::inbound::use_cases::screen::use_case::ScreenUseCaseImpl<
    ryo_screen::domain::clauses::service::ClausesService<I>,
    ryo_screen::domain::witness_run::service::WitnessRunService<I>,
    I,
>;
/// The screens' preparation: the price and the comparisons it binds globs through (ledger L47).
type CliPrepareScreens<I> =
    ryo_screen::inbound::use_cases::prepare_screens::use_case::PrepareScreensUseCaseImpl<
        CliScreens<I>,
    >;
/// The screen preparation uses both relation services when resolving the price's inputs.
struct CliScreens<I>(PhantomData<fn() -> I>);
impl<I: Instruments> ryo_screen::inbound::use_cases::prepare_screens::use_case::PrepareScreensEnv
    for CliScreens<I>
{
    type Price = ryo_screen::domain::price::service::PriceService<I>;
    type Compare = ryo_operators::compare::service::CompareService<I>;
    type Catalog = ryo_relations::CatalogService;
    type Description = ryo_relations::DescriptionService;
    type Instruments = I;
}
/// The parse the load holds: ryoql's parse over its syntax.
type CliParse<I> = ryo_ryoql::parse::service::ParseService<
    ryo_ryoql::syntax::service::SyntaxService<CliSyntax<I>>,
    I,
>;

/// The syntax marker: the parser takes the kit only (ledger L29).
struct CliSyntax<I>(PhantomData<fn() -> I>);
impl<I: Instruments> ryo_ryoql::syntax::service::SyntaxEnv for CliSyntax<I> {
    type Instruments = I;
}
/// The front checks' marker: the operator catalog belongs here, not to the parser (ledger L29).
struct CliCheck<I>(PhantomData<fn() -> I>);
impl<I: Instruments> ryo_ryoql::check::service::CheckEnv for CliCheck<I> {
    type Syntax = ryo_ryoql::syntax::service::SyntaxService<CliSyntax<I>>;
    type Catalog = ryo_relations::catalog::service::CatalogService;
    type Operators = ryo_operators::operator_catalog::service::OperatorCatalogService<I>;
    type Instruments = I;
}
/// The lowering's marker: comparisons, catalog, operators, passes and partition, each through `new`.
struct CliLower<I>(PhantomData<fn() -> I>);
impl<I: Instruments> ryo_plan::lower::service::LowerEnv for CliLower<I> {
    type Compare = ryo_operators::compare::service::CompareService<I>;
    type Catalog = ryo_relations::catalog::service::CatalogService;
    type Description = ryo_relations::DescriptionService;
    type Terms = ryo_relations::TermsService;
    type Operators = ryo_operators::operator_catalog::service::OperatorCatalogService<I>;
    type Passes = ryo_plan::passes::service::PassesService<I>;
    type Partition = ryo_plan::partition::service::PartitionService<I>;
    type Instruments = I;
}
/// The load's marker: parse, lower and the prepare of each rule's load-time plan (ledger L24).
struct CliLoad<I>(PhantomData<fn() -> I>);
impl<I: Instruments> ryo_programs::load::service::LoadEnv for CliLoad<I> {
    type Parse = CliParse<I>;
    type Lower = ryo_plan::lower::service::LowerService<CliLower<I>>;
    type Terms = ryo_relations::TermsService;
    type Prepare = ryo_operators::prepare::service::PrepareService<CliKernels<I>, I>;
    type Instruments = I;
}
/// The bind's marker: the worker's lowering and prepare (owner D1).
struct CliBind<I>(PhantomData<fn() -> I>);
impl<I: Instruments> ryo_programs::bind::service::BindEnv for CliBind<I> {
    type Lower = ryo_plan::lower::service::LowerService<CliLower<I>>;
    type Prepare = ryo_operators::prepare::service::PrepareService<CliKernels<I>, I>;
    type Instruments = I;
}
/// The scan's marker: execute's seven collaborators.
struct CliScan<I>(PhantomData<fn() -> I>);
impl<I: Instruments> ryo_execute::inbound::use_cases::scan::use_case::ScanEnv for CliScan<I> {
    type Catalog = ryo_relations::CatalogService;
    type Terms = ryo_relations::TermsService;
    type Stores = CliStores<I>;
    type ScreeningPass =
        ryo_execute::domain::screening_pass::service::ScreeningPassService<CliScreen<I>, I>;
    type Run = CliRun<I>;
    type Bind = ryo_programs::bind::service::BindService<CliBind<I>>;
    type PrepareScreens = CliPrepareScreens<I>;
    type Locate = ryo_tree::locate::service::LocateService<I>;
    type Instruments = I;
}
/// The cross-file's marker: `B` is what lint's `resident_memory` answers, the rows edge's per-rule budget (project
/// decision 5), named by the generic because the factory answers an `impl RuleBudget`.
struct CliCrossFile<I, B>(PhantomData<fn() -> (I, B)>);
impl<I: Instruments, B: ryo_cross_file::domain::budget::interface::RuleBudget>
    ryo_cross_file::inbound::use_cases::cross_file::use_case::CrossFileEnv for CliCrossFile<I, B>
{
    type Stores = CliStores<I>;
    type Locate = ryo_tree::locate::service::LocateService<I>;
    type Run = CliRun<I>;
    type Spread = ryo_cross_file::domain::spread::service::SpreadService<I>;
    type Budget = B;
    type Instruments = I;
}
/// Lint's marker: the scan, the receive, the cross-file run and the spread, all over one kit.
struct CliLint<I, B, D, G>(PhantomData<fn() -> (I, B, D, G)>);
impl<I: Instruments, B: ryo_cross_file::domain::budget::interface::RuleBudget, D, G>
    ryo_lint::inbound::use_cases::lint::use_case::LintEnv for CliLint<I, B, D, G>
where
    D: ryo_corpus::outbound::corpus::interface::CorpusPort + 'static,
    G: ryo_corpus::outbound::corpus::interface::CorpusPort + 'static,
{
    type DiskCorpus = D;
    type GivenCorpus = G;
    type Scan = ryo_execute::inbound::use_cases::scan::use_case::ScanUseCaseImpl<CliScan<I>>;
    type Receive = ryo_cross_file::inbound::use_cases::receive::use_case::ReceiveUseCaseImpl<I>;
    type CrossFile = ryo_cross_file::inbound::use_cases::cross_file::use_case::CrossFileUseCaseImpl<
        CliCrossFile<I, B>,
    >;
    type Spread = ryo_scheduler::inbound::use_cases::spread::use_case::SpreadUseCaseImpl<I>;
    type Instruments = I;
}

/// Finding 1 (every constructor shape): the lowering accepts seven collaborators and the kit
/// (mirrors `pub(crate) fn build(` @f4ae3bd802:crates/ryo/cli/src/resources/query/run/composition.rs:23).
fn lower<I: Instruments>(kit: &I) -> ryo_plan::lower::service::LowerService<CliLower<I>> {
    ryo_plan::lower::service::LowerService::new(
        ryo_operators::compare::service::CompareService::new(kit.clone()),
        ryo_relations::catalog::service::CatalogService::default(),
        ryo_relations::DescriptionService::default(),
        ryo_relations::TermsService::default(),
        ryo_operators::operator_catalog::service::OperatorCatalogService::new(kit.clone()),
        ryo_plan::passes::service::PassesService::new(kit.clone()),
        ryo_plan::partition::service::PartitionService::new(kit.clone()),
        kit.clone(),
    )
}

/// Finding 1 and ledger L29: `query validate`'s use case, the front checks holding the operator catalog (mirrors
/// `service: ValidateUseCaseImpl::new(` @2a207464c:crates/ryo/cli/src/resources/query/validate/composition.rs:33).
fn validate<I: Instruments>(
    port: Arc<dyn LanguagePort>,
    kit: &I,
) -> ryo_validate::inbound::use_cases::validate::use_case::ValidateUseCaseImpl<I> {
    let check = ryo_ryoql::check::service::CheckService::<CliCheck<I>>::new(
        ryo_ryoql::syntax::service::SyntaxService::new(kit.clone()),
        ryo_relations::catalog::service::CatalogService::default(),
        ryo_operators::operator_catalog::service::OperatorCatalogService::new(kit.clone()),
        kit.clone(),
    );
    ryo_validate::inbound::use_cases::validate::use_case::ValidateUseCaseImpl::new(
        ryo_validate::inbound::use_cases::validate::use_case::ValidatePorts {
            check: Arc::new(ryo_validate::outbound::check::factory::ryoql(check)),
            judge: Arc::new(ryo_validate::outbound::judge::factory::plan(lower(kit))),
            language: port,
            instruments: kit.clone(),
        },
    )
}

/// Finding 3 and ledger L87: lint's refusal port over validate, every refusal spanned as build 139's edge worded it
/// (mirrors `match validate(linked, ValidateRequest { query, hosted, observations: Vec::new() }) {`
/// @2a207464c:crates/ryo/crates/sdk/src/resources/linter/lint/session/entry.rs:200).
struct CliRefusal<V: ValidateUseCase> {
    /// The validate use case `query validate` also composes; asked only for a rule lowering refused (owner D3).
    validate: V,
}
impl<V: ValidateUseCase> ryo_lint::RefusalPort for CliRefusal<V> {
    fn refusal(
        &self,
        query: ryo_ryoql::RyoQlQuery,
        hosted: &[ryo_relations::HostedRelation],
    ) -> ryo_lint::Refusal {
        let whole = ryo_ryoql::QuerySpan {
            start: ryo_ryoql::ByteOffset::from(0_usize),
            end: ryo_ryoql::ByteOffset::from(<&str>::from(query.root()).len()),
        };
        let request = ryo_validate::ValidateRequest {
            named: Vec::new(),
            observations: Vec::new(),
            text: query,
            hosted: hosted.to_vec(),
        };
        match self.validate.validate(request) {
            Ok(_) => ryo_lint::Refusal::Unspanned,
            Err(ryo_validate::ValidateError::Refused { error }) => {
                ryo_lint::Refusal::Spanned(error)
            }
            Err(ryo_validate::ValidateError::Uncompilable { error }) => {
                let message = error.to_string();
                let diagnostic = match error.origin {
                    ryo_ryoql::Attribution::Located(origin) if attributed(&origin) => {
                        ryo_ryoql::CheckError::Located {
                            error: Box::new(ryo_ryoql::CheckError::Invalid {
                                span: error.span,
                                message: error.message,
                            }),
                            origin,
                        }
                    }
                    _ => ryo_ryoql::CheckError::Invalid {
                        span: whole,
                        message: message.into(),
                    },
                };
                ryo_lint::Refusal::Spanned(diagnostic.into())
            }
            Err(ryo_validate::ValidateError::UnknownKind { reason, origin }) => {
                let error = match origin {
                    ryo_ryoql::Attribution::Located(origin) if attributed(&origin) => {
                        ryo_ryoql::CheckError::Located {
                            error: Box::new(ryo_ryoql::CheckError::Invalid {
                                span: origin.span,
                                message: reason,
                            }),
                            origin,
                        }
                    }
                    _ => ryo_ryoql::CheckError::Invalid {
                        span: whole,
                        message: reason,
                    },
                };
                ryo_lint::Refusal::Spanned(ryo_ryoql::RefusedQuery::from(error))
            }
        }
    }
}

/// Preserve named or traced origins as in sdk/resources/query/validate/schemas.rs:253.
fn attributed(origin: &ryo_ryoql::QueryOrigin) -> bool {
    <&str>::from(origin.source_id.text()) != "<query>" || !origin.trace.sites().is_empty()
}

/// The query-run preflight checks projected headings, including columns of an empty result (SDK run/schemas.rs:16).
struct Headings<I: Instruments> {
    /// Front checks shared with the command's composition.
    check: ryo_ryoql::check::service::CheckService<CliCheck<I>>,
    /// Typed judge providing the output columns in projection order.
    lower: ryo_plan::lower::service::LowerService<CliLower<I>>,
    /// Named schemas supplied by the registered languages.
    named: Vec<ryo_ryoql::NamedRelationSchema>,
}

impl<I: Instruments> ryo_lint::QueryHeadingsPort for Headings<I> {
    fn headings(
        &self,
        query: &ryo_ryoql::RyoQlQuery,
    ) -> Result<Vec<ryo_lint::Heading>, ryo_lint::Message> {
        use ryo_plan::Lower as _;
        use ryo_ryoql::Check as _;
        let checked = self
            .check
            .check(ryo_ryoql::QueryRequest {
                text: query.clone(),
                named: self.named.clone(),
                observations: Vec::new(),
                hosted: Vec::new(),
            })
            .map_err(|error| ryo_lint::Message(error.to_string().into()))?;
        let judged = self
            .lower
            .judge(&checked, &ryo_relations::KindVocabularies(Vec::new()))
            .map_err(|error| ryo_lint::Message(error.to_string().into()))?;
        Ok(judged
            .headings
            .into_iter()
            .map(|name| ryo_lint::Heading(name.0))
            .collect())
    }
}

/// Findings 1, 2 and 4, ledger L24, L39, L45, L47, L51, L55, L66: `query run`'s composition, every service handed the
/// kit through `new`; one scheduler held four times (the caller's, `LintPorts.scheduler`, lint's spread, the cross-file
/// spread); one `Stores` cloned to the scan and the population and moved into the cross-file use case; lint's one
/// keep-nothing adapter (owner D4); the rows edge's per-rule budget `budget` (mirrors
/// `Arc::new(scheduler::factory::rayon(started)),` @f4ae3bd802:crates/ryo/cli/src/resources/query/run/composition.rs:84).
fn query_run<I: Instruments>(
    languages: ryo_language::Languages,
    scheduler: Arc<dyn ryo_scheduler::SchedulerPort>,
    workers: ryo_scheduler::WorkerCount,
    skipped: ryo_corpus::SkippedDirectories,
    memory: ryo_lint::MemoryBudget,
    kit: I,
) -> Box<dyn RowsUseCase> {
    let scope_languages: Arc<[_]> = languages
        .0
        .iter()
        .map(|c| ryo_lint::ScopeLanguage {
            name: c.name().clone(),
            build: c.build().clone(),
        })
        .collect();
    let named = languages
        .0
        .iter()
        .flat_map(|c| c.walk().named_declarations())
        .map(|r| ryo_ryoql::NamedRelationSchema {
            name: ryo_relations::RelationName(<&str>::from(r.name).into()),
            columns: r
                .columns
                .iter()
                .map(|c| ryo_table::ShapeColumn {
                    name: ryo_table::ColumnName(<&str>::from(c.name).into()),
                    kind: c.kind,
                })
                .collect(),
        })
        .collect();
    let headings = Arc::new(Headings {
        named,
        lower: lower(&kit),
        check: ryo_ryoql::check::service::CheckService::<CliCheck<I>>::new(
            ryo_ryoql::syntax::service::SyntaxService::new(kit.clone()),
            ryo_relations::CatalogService::default(),
            ryo_operators::operator_catalog::service::OperatorCatalogService::new(kit.clone()),
            kit.clone(),
        ),
    });
    let port: Arc<dyn LanguagePort> = Arc::new(ryo_language::outbound::language::factory::linked(
        languages,
        kit.clone(),
    ));
    let lint = Box::new(move |bytes| {
        let kit = kit.clone();
        let budget = ryo_lint::outbound::budget::factory::resident_memory(
            ryo_lint::outbound::memory::factory::sysinfo(memory),
            bytes,
        );
        let kernels = CliKernels::new(
            ryo_operators::compare::service::CompareService::new(kit.clone()),
            kit.clone(),
        );
        let stores = CliStores::new(
            ryo_store::domain::column_pool::service::ColumnPoolService::new(),
            kit.clone(),
        );
        let syntax = ryo_ryoql::syntax::service::SyntaxService::<CliSyntax<I>>::new(kit.clone());
        let load = ryo_programs::load::service::LoadService::<CliLoad<I>>::new(
            ryo_ryoql::parse::service::ParseService::new(syntax, kit.clone()),
            lower(&kit),
            ryo_operators::prepare::service::PrepareService::new(kernels.clone(), kit.clone()),
            ryo_relations::TermsService::default(),
            kit.clone(),
        );
        let bind = ryo_programs::bind::service::BindService::<CliBind<I>>::new(
            lower(&kit),
            ryo_operators::prepare::service::PrepareService::new(kernels.clone(), kit.clone()),
            kit.clone(),
        );
        let run = || {
            CliRun::new(
                CliKernels::new(
                    ryo_operators::compare::service::CompareService::new(kit.clone()),
                    kit.clone(),
                ),
                ryo_operators::stops::service::StopsService::new(kit.clone()),
                kit.clone(),
            )
        };
        let screen = CliScreen::new(
            ryo_screen::domain::clauses::service::ClausesService::new(kit.clone()),
            ryo_screen::domain::witness_run::service::WitnessRunService::new(kit.clone()),
            kit.clone(),
        );
        let scan =
            ryo_execute::inbound::use_cases::scan::use_case::ScanUseCaseImpl::<CliScan<I>>::new(
                ryo_execute::domain::screening_pass::service::ScreeningPassService::new(
                    screen,
                    kit.clone(),
                ),
                run(),
                stores.clone(),
                bind,
                CliPrepareScreens::new(
                    ryo_screen::domain::price::service::PriceService::new(kit.clone()),
                    ryo_operators::compare::service::CompareService::new(kit.clone()),
                    ryo_relations::CatalogService::default(),
                    ryo_relations::DescriptionService::default(),
                    kit.clone(),
                ),
                ryo_tree::locate::service::LocateService::new(kit.clone()),
                ryo_relations::CatalogService::default(),
                ryo_relations::TermsService::default(),
                kit.clone(),
            );
        let population = ryo_cross_file::inbound::use_cases::project_population::use_case::ProjectPopulationUseCaseImpl::new(
        Arc::clone(&port),
        stores.clone(),
        kit.clone(),
    );
        let cross_file =
            ryo_cross_file::inbound::use_cases::cross_file::use_case::CrossFileUseCaseImpl::<
                CliCrossFile<I, _>,
            >::new(
                Arc::clone(&port),
                stores,
                run(),
                ryo_tree::locate::service::LocateService::new(kit.clone()),
                ryo_cross_file::domain::spread::service::SpreadService::new(
                    Arc::clone(&scheduler),
                    workers,
                    kit.clone(),
                ),
                budget,
                kit.clone(),
            );
        let corpus_kit = kit.clone();
        let given_kit = kit.clone();
        let skipped = skipped.clone();
        ryo_lint::inbound::use_cases::lint::use_case::LintPorts::<CliLint<I, _, _, _>> {
            scope_languages: Arc::clone(&scope_languages),
            languages: Arc::clone(&port),
            load: Arc::new(ryo_lint::outbound::load::factory::programs(load)),
            population: Arc::new(population),
            scan,
            receive: ryo_cross_file::inbound::use_cases::receive::use_case::ReceiveUseCaseImpl::new(
                kit.clone(),
            ),
            cross_file,
            disk_corpus: Box::new(move |root, given| {
                ryo_corpus::outbound::corpus::factory::ignore(
                    root.clone(),
                    given,
                    skipped.clone(),
                    corpus_kit.clone(),
                )
            }),
            given_corpus: Box::new(move |given, inventory| {
                ryo_corpus::outbound::corpus::factory::memory(given, inventory, given_kit.clone())
            }),
            globs: Arc::new(ryo_lint::outbound::path_globs::factory::globset()),
            kept_run: Arc::new(ryo_lint::outbound::kept_run::factory::off()),
            session_report: Arc::new(ryo_lint::outbound::session_report::factory::off()),
            refusal: Arc::new(CliRefusal {
                validate: validate(Arc::clone(&port), &kit),
            }),
            spread: ryo_scheduler::inbound::use_cases::spread::use_case::SpreadUseCaseImpl::new(
                Arc::clone(&scheduler),
                workers,
                kit.clone(),
            ),
            scheduler: Arc::clone(&scheduler),
            workers,
            instruments: kit,
        }
    });
    Box::new(
        ryo_lint::inbound::use_cases::rows::use_case::RowsUseCaseImpl::new(
            ryo_lint::inbound::use_cases::rows::use_case::RowsPorts {
                lint,
                headings,
                memory: Arc::new(ryo_lint::outbound::memory::factory::sysinfo(memory)),
            },
        ),
    )
}

/// Ledger L53 (consumer): the one language list built once, each language handed the kit, a bad fixed-name set
/// answered as an error (mirrors `pub(crate) fn linked() -> impl LanguagePort {`
/// @2a207464c:crates/ryo/cli/src/languages.rs:25).
fn connections<I: Instruments>(
    kit: &I,
) -> Result<ryo_language::Languages, ryo_language::FixedNamesError> {
    Ok(ryo_language::Languages(vec![
        ryo_css::linked(kit.clone())?,
        ryo_go::linked(kit.clone())?,
        ryo_html::linked(kit.clone())?,
        ryo_json::linked(kit.clone())?,
        ryo_markdown::linked(kit.clone())?,
        ryo_python::linked(kit.clone())?,
        ryo_rust::linked(kit.clone())?,
        ryo_toml::linked(kit.clone())?,
        ryo_typescript::linked(kit.clone())?,
    ]))
}

/// Only the two private edge fields read by the worker composition (resources.rs:68-82).
struct CommandEdge {
    /// Machine capacity used when determining the pool size.
    machine: ryo_scheduler::WorkerCount,
    /// Language exclusions owned before the connection set moves.
    skipped: ryo_corpus::SkippedDirectories,
}
/// Actual ownership of the two selected payloads (resources/query.rs:16-20).
enum CommandRequest {
    /// A parsed rows request and its CLI byte budget.
    Run(ryo_lint::RunRequest, u64),
    /// A full standalone check.
    Validate(ryo_validate::ValidateRequest),
}
/// Borrow the single connection set for edge creation, then move it and I into the selected leaf (resources.rs).
fn dispatch<I: Instruments>(
    request: CommandRequest,
    machine: ryo_scheduler::WorkerCount,
    kit: I,
) -> Result<(), String> {
    let languages = connections(&kit).map_err(|e| fixed(&e))?;
    let edge = edge_at(&languages, machine);
    match request {
        CommandRequest::Run(request, bytes) => {
            run_query(&edge, languages, request, bytes, kit).map(drop)
        }
        CommandRequest::Validate(request) => validate_query(&edge, languages, request, kit),
    }
}
/// Preserve the actual language-key order while forming the owned corpus value (resources.rs:60).
fn edge_at(
    languages: &ryo_language::Languages,
    machine: ryo_scheduler::WorkerCount,
) -> CommandEdge {
    let skipped = ryo_corpus::SkippedDirectories(
        languages
            .skipped()
            .into_keys()
            .map(|key| <&'static str>::from(key).into())
            .collect(),
    );
    CommandEdge { machine, skipped }
}
/// Move the connections into the validate port after borrowing the edge for dispatch (validate/command.rs:35).
fn validate_query<I: Instruments>(
    _: &CommandEdge,
    languages: ryo_language::Languages,
    request: ryo_validate::ValidateRequest,
    kit: I,
) -> Result<(), String> {
    let port = Arc::new(ryo_language::outbound::language::factory::linked(
        languages,
        kit.clone(),
    ));
    validate(port, &kit)
        .validate(request)
        .map(drop)
        .map_err(|error| error.to_string())
}
/// Type witness for both byte-budget cases and the one scheduler passed to rows (query/run/command.rs:41-55).
fn run_query<I: Instruments>(
    edge: &CommandEdge,
    languages: ryo_language::Languages,
    request: ryo_lint::RunRequest,
    bytes: u64,
    kit: I,
) -> Result<ryo_lint::RunReport, String> {
    use ryo_scheduler::inbound::use_cases::workers_to_start::interface::WorkersToStartUseCase as _;
    let workers = ryo_scheduler::inbound::use_cases::workers_to_start::use_case::WorkersToStartUseCaseImpl::new(
        edge.machine,
        kit.clone(),
    )
    .workers_to_start(ryo_scheduler::WorkersAsked::from(0_usize));
    let scheduler: Arc<dyn ryo_scheduler::SchedulerPort> = Arc::new(
        ryo_scheduler::outbound::scheduler::factory::rayon(workers, kit.clone()),
    );
    let memory = std::num::NonZeroU64::new(bytes).map_or(
        ryo_lint::MemoryBudget::Machine,
        ryo_lint::MemoryBudget::Bytes,
    );
    let rows = query_run(
        languages,
        scheduler,
        workers,
        edge.skipped.clone(),
        memory,
        kit,
    );
    rows_result(rows.as_ref(), request).map_err(|error| error.to_string())
}

/// Ledger L48 (proof) and finding 6: the entry the tools package's `ryo-profile` calls with supplied arguments and the off kit (mirrors `ryo_cli::resources::run(here, machine)` @2a207464c:crates/ryo/cli/src/main.rs:41).
fn entry(
    here: ryo_language::RootPath,
    machine: ryo_scheduler::WorkerCount,
    args: Vec<std::ffi::OsString>,
) {
    let _ = ryo_cli::resources::run(
        here,
        machine,
        ryo_cli::resources::CommandLine(args),
        ryo_measure::InstrumentsOff::new(),
    );
}

/// Finding 5 and ledger L58: `LintError` is exhaustive, so a remedy names all 16 variants and needs no wildcard
/// (mirrors `impl Remedy for ryo_core::inbound::use_cases::lint::errors::LintError {`
/// @2a207464c:crates/ryo/cli/src/outcome/remedy.rs:71).
fn lint_next(error: &ryo_lint::LintError) -> &'static str {
    match error {
        ryo_lint::LintError::Rule { .. } | ryo_lint::LintError::MissingParameter { .. } => {
            "fix the query"
        }
        ryo_lint::LintError::ObservationBindings { .. } => "fix the bindings",
        ryo_lint::LintError::Io { .. } | ryo_lint::LintError::PathNotText { .. } => "fix the root",
        ryo_lint::LintError::TooLarge { .. } | ryo_lint::LintError::MemoryBudgetExceeded { .. } => {
            "raise the budget"
        }
        ryo_lint::LintError::DuplicateHostRelation { .. }
        | ryo_lint::LintError::HostCellKind { .. }
        | ryo_lint::LintError::HostRowWidth { .. } => "fix the host relation",
        ryo_lint::LintError::Execution { .. }
        | ryo_lint::LintError::ObservationExecution { .. }
        | ryo_lint::LintError::ProjectPath { .. }
        | ryo_lint::LintError::Provider { .. }
        | ryo_lint::LintError::SourceLanguage { .. }
        | ryo_lint::LintError::Unrunnable { .. } => "report",
    }
}

/// M3.9/M3.14: forward the rows result before printing its error (query/run/command.rs:50-56).
fn rows_result(
    rows: &dyn RowsUseCase,
    request: ryo_lint::RunRequest,
) -> Result<ryo_lint::RunReport, ryo_lint::RunError> {
    rows.rows(request)
}

/// The lint load port borrows program requests grouped for one call (sdk lint/session/entry.rs).
fn load_groups<'a>(
    port: &dyn ryo_lint::LoadPort,
    groups: &'a [ryo_programs::LoadRequest<'a>],
) -> Vec<ryo_programs::LoadedRules> {
    port.load(ryo_lint::LoadGroups { groups })
}

/// Adds context once to the existing fixed-name message (output.rs:200-209, sdk validate/schemas.rs).
#[derive(Debug)]
struct StartupFault<'a>(&'a ryo_language::FixedNamesError);
impl std::fmt::Display for StartupFault<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "language: {}", self.0)
    }
}
impl std::error::Error for StartupFault<'_> {}
/// Mirror fail's source-chain walk: the startup wrapper has already displayed the nested cause.
fn fixed(error: &ryo_language::FixedNamesError) -> String {
    use std::error::Error as _;
    let wrapped = StartupFault(error);
    let mut message = format!("error: {}", fault(&wrapped));
    let mut cause = wrapped.source();
    while let Some(source) = cause {
        message.push_str(": ");
        message.push_str(&source.to_string());
        cause = source.source();
    }
    message
}

/// The typed refusal implements Display for the validate diagnostic (validate/command.rs:28-30).
fn refused(error: &ryo_ryoql::RefusedQuery) -> String {
    error.to_string()
}

/// Ledger L24 (proof): the cross-file run reads each rule's own load-time plan (mirrors `let plan = &self.schedule.programs[rule].as_ref().unwrap().plan;`
/// @2a207464c:crates/ryo/crates/executor/src/check_session/replay/batch.rs:782).
fn rule_plan(programs: &ryo_programs::Programs, rule: ryo_operators::RuleOrdinal) -> usize {
    programs.plan(rule).demands().len() + programs.hosted(rule).len()
}

/// Ledger L39 (proof): the cross-file spread and lint's spread take the same `WorkerCount`, which is `Copy` (mirrors
/// `let _budget = finish::PoolBudget::for_workers(shards.len());` @2a207464c:crates/ryo/crates/executor/src/check_session/worker.rs:194).
fn same_count(
    count: ryo_scheduler::WorkerCount,
) -> (ryo_scheduler::WorkerCount, ryo_scheduler::WorkerCount) {
    (count, count)
}

/// M2.99: obtain the entry's machine count from its numeric value (cli/src/main.rs:41).
fn machine_count(raw: u32) -> u32 {
    u32::from(ryo_scheduler::WorkerCount::from(raw))
}

/// Ledger L51 (proof): the spread use case is generic over the kit (mirrors `Arc::new(scheduler::factory::rayon(started)),`
/// @f4ae3bd802:crates/ryo/cli/src/resources/query/run/composition.rs:84).
fn spread<I: Instruments>(
    port: Arc<dyn ryo_scheduler::SchedulerPort>,
    workers: ryo_scheduler::WorkerCount,
    kit: I,
) -> ryo_scheduler::inbound::use_cases::spread::use_case::SpreadUseCaseImpl<I> {
    ryo_scheduler::inbound::use_cases::spread::use_case::SpreadUseCaseImpl::new(port, workers, kit)
}

/// Inject the shared kernel preparer when constructing the plan service (upgrades.md section 4.3).
fn prepare<I: Instruments>(
    kit: I,
) -> ryo_operators::prepare::service::PrepareService<CliKernels<I>, I> {
    let kernels = CliKernels::new(
        ryo_operators::compare::service::CompareService::new(kit.clone()),
        kit.clone(),
    );
    ryo_operators::prepare::service::PrepareService::new(kernels, kit)
}

/// Worker rules are available as a slice and CheckError can be cloned (SDK query/run/schemas.rs:50).
fn worker_rules(
    rules: &[ryo_plan::WorkerRule],
    error: &ryo_ryoql::CheckError,
) -> (usize, ryo_ryoql::CheckError) {
    (rules.len(), error.clone())
}

/// A kept-call handle exposes scope lookup to a one-call consumer (SDK query/run/entry.rs:69).
fn kept(
    port: &dyn ryo_lint::KeptRunPort,
    inputs: &ryo_lint::ScopeInputs,
) -> Result<ryo_lint::KeptLookup, ryo_cache::CacheError> {
    Ok(port.lookup()?.scope(inputs))
}

/// What the private `Encoded` is: an answer's text and its JSON, object safe (mirror of the listed
/// `ryo_cli::output::Encoded`, which a test target cannot reach).
trait Answer: std::fmt::Display {
    /// Writes the answer's JSON.
    fn json(&self, to: &mut dyn std::io::Write, spacing: Spacing) -> std::io::Result<()>;
}
/// JSON layout passed to the answer encoder (output.rs).
enum Spacing {
    /// Single-line JSON for a finished document.
    Compact,
    /// Indented JSON for display.
    Indented,
}
/// Whether an installed subscriber draws into this run's slot.
enum Shown {
    /// Draw events into the shared slot.
    Drawn(Slot),
    /// Leave the global subscriber alone.
    Silent,
}
/// How an answer reaches stdout (mirror of the private `Document`).
enum Document {
    /// One JSON document, written only when the run ends well.
    Whole,
    /// Text, written row by row.
    Lines,
}
/// The run's one progress line, shared by the layer that draws it and the render that settles it (mirror of the
/// private `ProgressSlot`, in place of build 139's `static PROGRESS`).
#[derive(Clone, Default)]
struct Slot {
    /// The drawn line's message, or nothing when the line is down.
    line: Arc<Mutex<Vec<String>>>,
}
impl Slot {
    /// Takes the line down.
    fn settle(&self) {
        self.line
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clear();
    }
}
/// The private `Render`'s shape: object safe, `Send + Sync`, holding the run's slot (mirror).
trait Printing: Send + Sync {
    /// Supply a scoped stream and preserve completion errors.
    fn write_with(
        &self,
        body: Box<dyn FnOnce(Box<dyn std::io::Write + Send>) + '_>,
    ) -> std::io::Result<()>;
    /// Obtain the owned slot shared with the subscriber.
    fn progress_shown(&self) -> Shown;
    /// Prints one answer in the render's format.
    fn answer(&self, answer: &dyn Answer) -> std::io::Result<()>;
    /// How an answer reaches stdout.
    fn document(&self) -> Document;
    /// Takes the progress line down.
    fn settle(&self);
}
/// A JSON render over a held buffer and the run's slot (mirror of `JsonRender`).
struct JsonPrinting {
    /// The bytes written.
    out: Mutex<Vec<u8>>,
    /// The run's progress line.
    slot: Slot,
}
impl Printing for JsonPrinting {
    fn write_with(
        &self,
        body: Box<dyn FnOnce(Box<dyn std::io::Write + Send>) + '_>,
    ) -> std::io::Result<()> {
        body(Box::new(std::io::stdout()));
        Ok(())
    }
    fn progress_shown(&self) -> Shown {
        Shown::Drawn(self.slot.clone())
    }
    fn answer(&self, answer: &dyn Answer) -> std::io::Result<()> {
        self.settle();
        answer.json(
            &mut *self.out.lock().unwrap_or_else(PoisonError::into_inner),
            Spacing::Compact,
        )
    }
    fn document(&self) -> Document {
        Document::Whole
    }
    fn settle(&self) {
        self.slot.settle();
    }
}
/// The progress layer over the run's slot: a `'static` layer with no static of its own (mirror of `Progress`).
struct Progress {
    /// The run's progress line.
    slot: Slot,
}
impl<S: tracing::Subscriber> tracing_subscriber::Layer<S> for Progress {
    fn on_event(
        &self,
        _event: &tracing::Event<'_>,
        _context: tracing_subscriber::layer::Context<'_, S>,
    ) {
        self.slot
            .line
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(String::from("checking"));
    }
}

/// Findings 9 and 12: a JSON answer is written through the render (`Encoded::json`), the render tells `written` that
/// the document is whole, and the progress line lives in a slot the layer and the render share (mirrors
/// `if format != Format::Json {` @2a207464c:crates/ryo/cli/src/output.rs:165 and
/// `static PROGRESS: std::sync::Mutex<Option<indicatif::ProgressBar>> = std::sync::Mutex::new(None);`
/// @2a207464c:crates/ryo/cli/src/output/progress.rs:12).
fn printed(answer: &dyn Answer) -> (Box<dyn Printing>, Progress, bool) {
    let slot = Slot::default();
    let render: Box<dyn Printing> = Box::new(JsonPrinting {
        out: Mutex::new(Vec::new()),
        slot: slot.clone(),
    });
    let whole = matches!(render.document(), Document::Whole) && render.answer(answer).is_ok();
    (render, Progress { slot }, whole)
}

/// The precise capture excludes the render borrow while preserving the subscriber type (timings.rs:92-99).
enum ProgressLine<L> {
    /// Install the layer into the registry.
    Drawn(L),
    /// Leave progress silent.
    Silent,
}
/// Return a subscriber layer owning the slot with a precise capture independent of the render borrow.
fn layer<S>(render: &dyn Printing) -> ProgressLine<impl tracing_subscriber::Layer<S> + use<S>>
where
    S: tracing::Subscriber + for<'a> tracing_subscriber::registry::LookupSpan<'a>,
{
    match render.progress_shown() {
        Shown::Drawn(slot) => ProgressLine::Drawn(Progress { slot }),
        Shown::Silent => ProgressLine::Silent,
    }
}

/// Install an owned layer even when the render and the scoped callback borrow local state (output/pager.rs:49-73).
fn install(
    render: &dyn Printing,
) -> Result<std::io::Result<()>, tracing::subscriber::SetGlobalDefaultError> {
    use tracing_subscriber::layer::SubscriberExt as _;
    if let ProgressLine::Drawn(layer) = layer(render) {
        tracing::subscriber::set_global_default(tracing_subscriber::registry().with(layer))?;
    }
    let mut result = Ok(());
    let completion = render.write_with(Box::new(|mut out| {
        result = out.write_all(b"ok\n");
    }));
    Ok(completion.and(result))
}

/// Scope unwind safety to the one-shot invocation and keep cleanup outside (resources.rs:93-95).
fn guarded<I: Instruments>(kit: I, slot: Slot, command: impl FnOnce(I, Slot)) -> bool {
    let drawn = slot.clone();
    let outcome =
        std::panic::catch_unwind(std::panic::AssertUnwindSafe(move || command(kit, drawn)));
    slot.settle();
    outcome.is_ok()
}

/// A port accepts a counting validate use case without exposing any concrete engine service (SDK entry.rs:198-203).
fn counting(
    request: ryo_ryoql::RyoQlQuery,
    result: ryo_validate::ValidateError,
) -> (ryo_lint::Refusal, usize) {
    use ryo_lint::RefusalPort as _;
    /// Test double recording each call to the typed validation seam.
    struct Counting {
        /// Number of typed checks invoked.
        calls: std::sync::atomic::AtomicUsize,
        /// Fixed error delivered to the refusal mapper.
        result: ryo_validate::ValidateError,
    }
    impl ValidateUseCase for Counting {
        fn validate(
            &self,
            _: ryo_validate::ValidateRequest,
        ) -> Result<ryo_validate::ValidateReport, ryo_validate::ValidateError> {
            self.calls
                .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            Err(self.result.clone())
        }
    }
    let port = CliRefusal {
        validate: Counting {
            calls: 0.into(),
            result,
        },
    };
    (
        port.refusal(request, &[]),
        port.validate
            .calls
            .load(std::sync::atomic::Ordering::Relaxed),
    )
}

/// Read the row limit through the named boundary after parsing u64 (query/run/command.rs:25).
fn limit(raw: u64) -> usize {
    usize::from(ryo_lint::RowLimit::from(
        usize::try_from(raw).unwrap_or(usize::MAX),
    ))
}

/// Build the borrowed standalone query used before composing either leaf (validate/command.rs:25).
fn standalone(text: &str) -> Result<ryo_ryoql::RyoQlQuery, ryo_ryoql::QueryBundleError> {
    ryo_ryoql::RyoQlQuery::try_from(ryo_ryoql::QueryView::from(text))
}

/// The command can preserve a projected heading on a zero-row response (SDK run/schemas.rs:16).
fn preflight<E: ryo_lint::inbound::use_cases::lint::use_case::LintEnv>(
    ports: &ryo_lint::inbound::use_cases::rows::use_case::RowsPorts<E>,
    q: &ryo_ryoql::RyoQlQuery,
) -> Result<Vec<ryo_lint::Heading>, ryo_lint::Message> {
    ports.headings.headings(q)
}

/// A listed inventory keeps its shared paths for other requests (SDK lint/walk.rs).
fn listing(paths: &Arc<[ryo_language::FilePath]>) -> ryo_corpus::CorpusListing {
    ryo_corpus::CorpusListing::Listed(Arc::clone(paths))
}

/// A startup fault and a typed validate refusal fit the reporter's Error bound (output.rs:209).
fn fault<E: std::error::Error>(error: &E) -> String {
    error.to_string()
}

/// Exercise the CLI-facing error types and debug view without imposing collaborator bounds (output.rs:209).
fn reports<I: Instruments>(
    ports: &ryo_validate::inbound::use_cases::validate::use_case::ValidatePorts<I>,
    lint: &ryo_lint::LintError,
    validate: &ryo_validate::ValidateError,
) -> String {
    format!("{ports:?} {} {}", fault(lint), validate)
}

/// The product and fixture both name the measuring adapter through measure's contract (main.rs:41).
fn measured(point: ryo_measure::PointName, events: &ryo_measure::RecordedEvents) {
    let _: ryo_measure::Unmeasured = ryo_measure::InstrumentsOff::new().enter(point);
    ryo_measure::instruments::fixtures::tool_contract::reports_every_point(events, &[point]);
}

/// Exercise the actual terminal stream sequence and return both spawn and wait errors (output/pager.rs:49-73).
fn paged(
    command: &mut std::process::Command,
    body: Box<dyn FnOnce(Box<dyn std::io::Write + Send>) + '_>,
) -> std::io::Result<()> {
    use std::process::Stdio;
    match command.stdin(Stdio::piped()).spawn() {
        Ok(mut child) => {
            if let Some(pipe) = child.stdin.take() {
                body(Box::new(pipe));
            }
            child.wait().map(drop)
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            body(Box::new(std::io::stdout()));
            Ok(())
        }
        Err(error) => Err(error),
    }
}

/// The successful summary has just the two ordered name vectors serialized by validate/schemas.rs:42-46.
fn summary(
    check: &impl ryo_ryoql::Check,
    checked: &ryo_ryoql::CheckedQuery,
) -> (
    Vec<ryo_relations::RelationName>,
    Vec<ryo_operators::OperatorName>,
) {
    let summary: ryo_ryoql::QuerySummary = check.summary(checked);
    (summary.relations, summary.operators)
}

/// A linked-language fixture may use checked static text and read the expected cell (M2.113).
fn expected_name() -> ryo_language::contract::ExpectedCell {
    const NAME: ryo_language::contract::ExpectedText =
        ryo_language::contract::name(ryo_language::contract::ExpectedName::literal(b"name"));
    NAME.cell()
}
