// Compile probes of edges/cli: the `query run` and `query validate` compositions written against the listings they
// compose, the entry the tools package calls, and the private shapes (mirrored) the command line moves its code into.
use std::marker::PhantomData;
use std::sync::{Arc, Mutex, PoisonError};

use ryo_language::LanguagePort;
use ryo_lint::inbound::use_cases::lint::use_case::LintEnv;
use ryo_lint::inbound::use_cases::rows::interface::RowsUseCase;
use ryo_lint::inbound::use_cases::rows::use_case::{RowsPorts, RowsUseCaseImpl};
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
    ryo_store::Stores<ryo_store::domain::column_pool::service::ColumnPoolService<I>, I>;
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
    type Catalog = ryo_relations::CatalogService;
    type Lower = ryo_plan::lower::service::LowerService<CliLower<I>>;
    type Prepare = ryo_operators::prepare::service::PrepareService<CliKernels<I>, I>;
    type Instruments = I;
}
/// The per-file screening pass receives its concrete screen and the command kit.
struct PassEnv<I>(PhantomData<fn() -> I>);
impl<I: Instruments> ryo_execute::domain::screening_pass::service::ScreeningPassEnv for PassEnv<I> {
    type Screen = CliScreen<I>;
    type Instruments = I;
}

/// Population resolves each selected layout using the catalog and descriptions supplied by the CLI.
struct PopEnv<I>(PhantomData<fn() -> I>);
impl<I: Instruments>
    ryo_cross_file::inbound::use_cases::project_population::use_case::ProjectPopulationEnv
    for PopEnv<I>
{
    type Stores = CliStores<I>;
    type Catalog = ryo_relations::CatalogService;
    type Description = ryo_relations::DescriptionService;
    type Instruments = I;
}

/// The CLI supplies the registered whole-file openers alongside the scan services.
struct CliScan<I>(PhantomData<fn() -> I>);
impl<I: Instruments> ryo_execute::inbound::use_cases::scan::use_case::ScanEnv for CliScan<I> {
    type Openers = Entries<Self>;
    type Catalog = ryo_relations::CatalogService;
    type Terms = ryo_relations::TermsService;
    type Stores = CliStores<I>;
    type ScreeningPass =
        ryo_execute::domain::screening_pass::service::ScreeningPassService<PassEnv<I>>;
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
    type Compiled = ryo_lint::PathGlobs;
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
fn validate<I: Instruments, L: LanguagePort + 'static>(
    port: Arc<L>,
    kit: &I,
) -> impl ValidateUseCase + use<I, L> {
    let check = ryo_ryoql::check::service::CheckService::<CliCheck<I>>::new(
        ryo_ryoql::syntax::service::SyntaxService::new(kit.clone()),
        ryo_relations::catalog::service::CatalogService::default(),
        ryo_operators::operator_catalog::service::OperatorCatalogService::new(kit.clone()),
        kit.clone(),
    );
    ryo_validate::inbound::use_cases::validate::use_case::ValidateUseCaseImpl::new(
        ryo_validate::inbound::use_cases::validate::use_case::ValidatePorts {
            check: ryo_validate::outbound::check::factory::ryoql(check, kit.clone()),
            judge: ryo_validate::outbound::judge::factory::plan(lower(kit), kit.clone()),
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
            Err(ryo_validate::ValidateError::UnknownKind {
                reason,
                origin,
                span,
            }) => {
                let error = match origin {
                    ryo_ryoql::Attribution::Located(origin) if attributed(&origin) => {
                        ryo_ryoql::CheckError::Located {
                            error: Box::new(ryo_ryoql::CheckError::Invalid {
                                span,
                                message: reason,
                            }),
                            origin,
                        }
                    }
                    _ => ryo_ryoql::CheckError::Invalid {
                        span,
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
            .map_err(|error| {
                ryo_lint::Message::from(ryo_ryoql::RefusedQuery::from(error).to_string())
            })?;
        let judged = self
            .lower
            .judge(&checked, &ryo_relations::KindVocabularies(Vec::new()))
            .map_err(|error| ryo_lint::Message::from(error.to_string()))?;
        Ok(judged
            .headings
            .into_iter()
            .map(|name| ryo_lint::Heading::from(String::from(name)))
            .collect())
    }
}

/// Findings 1, 2 and 4, ledger L24, L39, L45, L47, L51, L55, L66: `query run`'s composition, every service handed the
/// kit through `new`; the injected scheduler forwarded to the lint ports and spread constructors; one `Stores` cloned to the scan and the population and moved into the cross-file use case; lint's one
/// keep-nothing adapter (owner D4); the rows edge's per-rule budget `budget` (mirrors
/// `Arc::new(scheduler::factory::rayon(started)),` @f4ae3bd802:crates/ryo/cli/src/resources/query/run/composition.rs:84).
fn rows_ports<I: Instruments>(
    registered: Registered<I>,
    scheduler: Arc<dyn ryo_scheduler::SchedulerPort>,
    workers: ryo_scheduler::WorkerCount,
    skipped: ryo_corpus::SkippedDirectories,
    memory: ryo_lint::MemoryBudget,
    kit: I,
) -> RowsPorts<impl LintEnv> {
    let Registered { languages, openers } = registered;
    let scope_languages: Arc<[_]> = languages
        .0
        .iter()
        .map(|c| ryo_lint::ScopeLanguage {
            name: c.name().clone(),
            build: c.build().clone(),
            configuration: ryo_lint::ScopeConfiguration::from(
                <&str>::from(c.walk().configuration_identity()).to_owned(),
            ),
        })
        .collect();
    let named = languages
        .0
        .iter()
        .flat_map(|c| c.walk().named_declarations())
        .map(|r| ryo_ryoql::NamedRelationSchema {
            name: ryo_relations::RelationName::from(<&str>::from(r.name).to_owned()),
            columns: r
                .columns
                .iter()
                .map(|c| ryo_table::ShapeColumn {
                    name: ryo_table::ColumnName::from(<&str>::from(c.name).to_owned()),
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
    let port = Arc::new(ryo_language::outbound::language::factory::linked(
        languages,
        kit.clone(),
    ));
    let instruments = kit.clone();
    let disk_kit = kit.clone();
    let disk_skipped = skipped.clone();
    let memory_port = Arc::new(ryo_lint::outbound::memory::factory::sysinfo(
        memory,
        kit.clone(),
    ));
    let lint = Box::new(move |bytes| {
        let kit = kit.clone();
        let budget = ryo_lint::outbound::budget::factory::resident_memory(
            ryo_lint::outbound::memory::factory::sysinfo(memory, kit.clone()),
            bytes,
            kit.clone(),
        );
        let kernels = CliKernels::new(
            ryo_operators::compare::service::CompareService::new(kit.clone()),
            kit.clone(),
        );
        let stores = CliStores::new(
            ryo_store::domain::column_pool::service::ColumnPoolService::new(kit.clone()),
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
            ryo_relations::CatalogService::default(),
            kit.clone(),
        );
        let run = || {
            CliRun::new(
                kernels.clone(),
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
                ryo_execute::domain::screening_pass::service::ScreeningPassService::<PassEnv<I>>::new(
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
                openers.clone(),
                kit.clone(),
            );
        let population = ryo_cross_file::inbound::use_cases::project_population::use_case::ProjectPopulationUseCaseImpl::<PopEnv<I>>::new(
        port.clone(),
        stores.clone(),
        ryo_relations::CatalogService::default(),
        ryo_relations::DescriptionService::default(),
        kit.clone(),
    );
        let cross_file =
            ryo_cross_file::inbound::use_cases::cross_file::use_case::CrossFileUseCaseImpl::<
                CliCrossFile<I, _>,
            >::new(
                port.clone(),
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
            languages: port.clone(),
            load: Arc::new(ryo_lint::outbound::load::factory::programs(
                load,
                kit.clone(),
            )),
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
            globs: Arc::new(ryo_lint::outbound::path_globs::factory::globset(
                kit.clone(),
            )),
            kept_run: Arc::new(ryo_lint::outbound::kept_run::factory::off(kit.clone())),
            session_report: Arc::new(ryo_lint::outbound::session_report::factory::off(
                kit.clone(),
            )),
            refusal: Arc::new(CliRefusal {
                validate: validate(port.clone(), &kit),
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
    RowsPorts {
        lint,
        headings,
        memory: memory_port,
        instruments,
        disk: Box::new(move |root| {
            ryo_corpus::outbound::corpus::factory::ignore(
                root.clone(),
                Vec::new(),
                disk_skipped.clone(),
                disk_kit.clone(),
            )
        }),
    }
}

/// A CLI-local scheduler exposes pool ownership without starting worker threads.
#[derive(Debug)]
struct LocalScheduler;

impl ryo_scheduler::SchedulerPort for LocalScheduler {
    fn run(
        &self,
        workers: &mut [Box<dyn FnMut(ryo_scheduler::JobNumber) + Send + '_>],
        count: ryo_scheduler::JobCount,
    ) -> Result<(), ryo_scheduler::SchedulerError> {
        let Some(worker) = workers.first_mut() else {
            return Err(ryo_scheduler::SchedulerError::NoWorkers);
        };
        for index in 0..u32::from(count) {
            worker(ryo_scheduler::JobNumber::from(index));
        }
        Ok(())
    }

    fn on_owner(&self, work: &mut (dyn FnMut() + Send)) -> Result<(), ryo_scheduler::SchedulerError> {
        work();
        Ok(())
    }
}

/// Exercise the production ports builder before the scheduler is hidden (CLI run/composition.rs:84).
fn scheduler_owners(
    registered: Registered<PointCounter>,
    workers: ryo_scheduler::WorkerCount,
    skipped: ryo_corpus::SkippedDirectories,
    bytes: ryo_lint::MemoryBytes,
    kit: PointCounter,
) {
    let scheduler: Arc<dyn ryo_scheduler::SchedulerPort> = Arc::new(LocalScheduler);
    let ports = rows_ports(
        registered,
        scheduler.clone(),
        workers,
        skipped,
        ryo_lint::MemoryBudget::Machine,
        kit,
    );
    let lint = (ports.lint)(bytes);
    assert!(Arc::ptr_eq(&lint.scheduler, &scheduler));
}

/// A registrar receives each concrete supplier before the whole-file worker is erased (U1).
fn registered<I: Instruments, R: ryo_language::LanguageRegistration>(
    kit: &I,
    registrar: &mut R,
) -> Result<Vec<R::Registered>, ryo_language::FixedNamesError> {
    Ok(vec![
        ryo_css::register(kit.clone(), registrar)?,
        ryo_go::register(kit.clone(), registrar)?,
        ryo_html::register(kit.clone(), registrar)?,
        ryo_json::register(kit.clone(), registrar)?,
        ryo_markdown::register(kit.clone(), registrar)?,
        ryo_python::register(kit.clone(), registrar)?,
        ryo_rust::register(kit.clone(), registrar)?,
        ryo_toml::register(kit.clone(), registrar)?,
        ryo_typescript::register(kit.clone(), registrar)?,
    ])
}

/// Metadata and worker registration share the single checked walk from each language factory.
struct SharedWalk<W>(Arc<W>);

impl<W: ryo_language::WalkEngine> ryo_language::WalkEngine for SharedWalk<W> {
    fn capabilities(&self) -> Vec<ryo_relations::OptionalCapability> {
        self.0.capabilities()
    }
    fn configuration_identity(&self) -> ryo_language::ParseConfigurationIdentity<'_> {
        self.0.configuration_identity()
    }
    fn coverage(&self, relation: ryo_relations::Relation) -> ryo_language::Coverage {
        self.0.coverage(relation)
    }
    fn includes_expansions(&self, relation: ryo_relations::Relation) -> ryo_relations::Expansions {
        self.0.includes_expansions(relation)
    }
    fn kind_count(&self) -> ryo_table::Count {
        self.0.kind_count()
    }
    fn named_declarations(&self) -> &'static [ryo_language::FileRelation] {
        self.0.named_declarations()
    }
    fn open(&self) -> Box<dyn ryo_language::NumberedReader + '_> {
        self.0.open()
    }
    fn projections(&self) -> &'static [ryo_relations::Relation] {
        self.0.projections()
    }
    fn recognizes(
        &self, path: ryo_language::SourcePath<'_>, naming: ryo_language::LanguageNaming,
    ) -> ryo_language::Recognition {
        self.0.recognizes(path, naming)
    }
    fn skips(&self) -> &'static [ryo_language::SkippedDirectory] {
        self.0.skips()
    }
    fn source_words(&self) -> ryo_language::SourceWords {
        self.0.source_words()
    }
    fn spells(&self, kind: ryo_tree::KindBits) -> ryo_language::TextCarriage {
        self.0.spells(kind)
    }
    fn unknown_reasons(&self) -> &'static [ryo_relations::UnknownName] {
        self.0.unknown_reasons()
    }
    fn uses_project(&self) -> ryo_language::ProjectUse {
        self.0.uses_project()
    }
    fn vocabulary(&self) -> ryo_language::WalkVocabulary {
        self.0.vocabulary()
    }
}

use ryo_execute::ScanResult;
use ryo_language::LanguageNumber;
use ryo_table::StoreFactory;
use ryo_execute::inbound::use_cases::scan::use_case::{ScanEnv, ScanUseCaseImpl};
use ryo_execute::{WholeFileOpeners, WholeFileWorker, WorkerFile};

/// Retain one typed reader and the injected execution service across this job's files (check_session.rs:989).
struct RegisteredWorker<'s, E, R> {
    /// Supplies the run, pass, locator and instruments used by this visit.
    service: &'s ScanUseCaseImpl<E>,
    /// Keeps the provider's concrete reader state between files.
    reader: R,
}

impl<E: ScanEnv, R: ryo_language::TypedReader> WholeFileWorker<<E::Stores as StoreFactory>::Store, E::Locate>
    for RegisteredWorker<'_, E, R> {
    fn scan(&mut self, file: WorkerFile<'_, '_, <E::Stores as StoreFactory>::Store, E::Locate>) -> ScanResult {
        file.visit_with(self.service, &mut self.reader)
    }
}

/// One registered provider opens its reader before whole-file dispatch erases the worker type.
trait Entry<E: ScanEnv>: Send + Sync {
    /// Open one worker for the selected ordinal and retain its typed reader between files.
    fn open<'s>(&'s self, service: &'s ScanUseCaseImpl<E>)
        -> Box<dyn WholeFileWorker<<E::Stores as StoreFactory>::Store, E::Locate> + 's>;
}

impl<E: ScanEnv, W: ryo_language::inbound::use_cases::walk::interface::WalkUseCase, I: ryo_measure::Instruments>
    Entry<E> for ryo_language::NumberedWalk<W, I> {
    fn open<'s>(&'s self, service: &'s ScanUseCaseImpl<E>)
        -> Box<dyn WholeFileWorker<<E::Stores as StoreFactory>::Store, E::Locate> + 's> {
        Box::new(RegisteredWorker { service, reader: self.open_typed() })
    }
}

/// The scan retains a shared vector ordered by the registration ordinal.
struct Entries<E: ScanEnv>(Arc<[Arc<dyn Entry<E>>]>);

impl<E: ScanEnv> WholeFileOpeners<E> for Entries<E> {
    fn open<'s>(&'s self, language: LanguageNumber, service: &'s ScanUseCaseImpl<E>)
        -> Box<dyn WholeFileWorker<<E::Stores as StoreFactory>::Store, E::Locate> + 's> {
        self.0[u32::from(language) as usize].open(service)
    }
}


impl<E: ScanEnv> Clone for Entries<E> {
    fn clone(&self) -> Self { Self(Arc::clone(&self.0)) }
}

/// Production registration keeps the checked provider alive in both halves of the pair.
struct CliRegistration<I>(PhantomData<fn() -> I>);

impl<I: Instruments> ryo_language::LanguageRegistration for CliRegistration<I> {
    type Registered = (ryo_language::LanguageConnection, Arc<dyn Entry<CliScan<I>>>);

    fn register<W: ryo_language::inbound::use_cases::walk::interface::WalkUseCase,
        K: Instruments, P: ryo_language::ProjectEngine + 'static>(
        &mut self, name: ryo_relations::LanguageName, build: ryo_language::LanguageBuild,
        walk: ryo_language::NumberedWalk<W, K>, project: P,
    ) -> Self::Registered {
        let walk = Arc::new(walk);
        let metadata = ryo_language::LanguageConnection::new(name, build, SharedWalk(walk.clone()), project);
        (metadata, walk)
    }
}

/// The same ordinal identifies a language to the lint port and its worker to execute.
struct Registered<I: Instruments> {
    /// Supplies names, capabilities, vocabulary and metadata to the language port.
    languages: ryo_language::Languages,
    /// Opens the typed provider for an active language at worker creation.
    openers: Entries<CliScan<I>>,
}

/// Construct the registry from the same ordered pairs as the metadata port.
fn run_languages<I: Instruments>(kit: &I) -> Result<Registered<I>, ryo_language::FixedNamesError> {
    let pairs = registered(kit, &mut CliRegistration::<I>(PhantomData))?;
    let (metadata, workers): (Vec<_>, Vec<_>) = pairs.into_iter().unzip();
    Ok(Registered { languages: ryo_language::Languages(metadata), openers: Entries(workers.into()) })
}

/// Record the CLI's selection without opening a language reader.
#[derive(Default)]
struct RecordingEntry(std::sync::atomic::AtomicUsize);

/// The entry supplies this local worker so selection requires no file or scan result.
struct UnusedWorker;

impl<S: ryo_table::Tables, L: ryo_tree::Locate> WholeFileWorker<S, L> for UnusedWorker {
    fn scan(&mut self, _: WorkerFile<'_, '_, S, L>) -> ScanResult {
        unreachable!("selecting an entry does not submit a file")
    }
}

impl<E: ScanEnv> Entry<E> for RecordingEntry {
    fn open<'s>(&'s self, _: &'s ScanUseCaseImpl<E>)
        -> Box<dyn WholeFileWorker<<E::Stores as StoreFactory>::Store, E::Locate> + 's> {
        self.0.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        Box::new(UnusedWorker)
    }
}

/// CLI dispatch opens only the entry at the requested ordinal (check_session.rs:989).
fn selected_entry(service: &ScanUseCaseImpl<CliScan<PointCounter>>) {
    use std::sync::atomic::Ordering::Relaxed;
    let first = Arc::new(RecordingEntry::default());
    let second = Arc::new(RecordingEntry::default());
    let entries: Vec<Arc<dyn Entry<CliScan<PointCounter>>>> = vec![first.clone(), second.clone()];
    let entries = Entries(entries.into());
    let _worker = entries.open(LanguageNumber::from(1_u32), service);
    assert_eq!(first.0.load(Relaxed), 0);
    assert_eq!(second.0.load(Relaxed), 1);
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
/// Build each selected provider once and preserve both halves of its registration at scan dispatch (resources.rs).
fn dispatch<I: Instruments>(
    request: CommandRequest, machine: ryo_scheduler::WorkerCount, kit: I,
) -> Result<(), String> {
    let registered = run_languages(&kit).map_err(|e| fixed(&e))?;
    let edge = edge_at(&registered.languages, machine);
    match request {
        CommandRequest::Run(request, bytes) => run_query(&edge, registered, request, bytes, kit).map(drop),
        CommandRequest::Validate(request) => validate_query(&edge, registered.languages, request, kit),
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
            .map(|key| ryo_language::FilePath::from(<&'static str>::from(key).to_owned()))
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
    registered: Registered<I>,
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
    let ports = rows_ports(
        registered,
        scheduler,
        workers,
        edge.skipped.clone(),
        memory,
        kit,
    );
    rows_result(&RowsUseCaseImpl::new(ports), request).map_err(|error| error.to_string())
}

/// Standalone command-tree contract at build 139 tests/command_tree.rs:70 exercises the library's public tree.
fn command_tree_contract() {
    ryo_cli::resources::command().debug_assert();
}

/// Ledger L48 (proof) and finding 6: the entry the tools package's `ryo-profile` calls with supplied arguments and a CLI-local measuring kit (mirrors `ryo_cli::resources::run(here, machine)` @2a207464c:crates/ryo/cli/src/main.rs:41).
fn entry(
    here: ryo_language::RootPath,
    machine: ryo_scheduler::WorkerCount,
    args: Vec<std::ffi::OsString>,
    kit: PointCounter,
) {
    let _ = ryo_cli::resources::run(
        here,
        machine,
        ryo_cli::resources::CommandLine(args),
        kit,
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
fn reports<C, J, L, I>(
    ports: &ryo_validate::inbound::use_cases::validate::use_case::ValidatePorts<C, J, L, I>,
    lint: &ryo_lint::LintError,
    validate: &ryo_validate::ValidateError,
) -> String {
    format!("{ports:?} {} {}", fault(lint), validate)
}

/// Test-owned kit counts entries at the selected production point across worker clones.
#[derive(Clone)]
struct PointCounter {
    /// The point whose invocation count the composition test checks.
    point: ryo_measure::PointName,
    /// All worker clones contribute to the same observation.
    count: Arc<std::sync::atomic::AtomicUsize>,
}

impl Instruments for PointCounter {
    type Start = ();
    fn enter(&self, point: ryo_measure::PointName) {
        if point == self.point {
            self.count.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        }
    }
    fn leave(&self, _: (), _: ryo_measure::RowsIn, _: ryo_measure::RowsOut) {}
    fn outcome(&self, _: ryo_measure::PointName, _: ryo_measure::OutcomeName) {}
}

/// Verify the command forwards a rows request once and preserves the refusal supplied by its dependency.
fn local_rows_refusal(request: ryo_lint::RunRequest, error: ryo_lint::RunError) {
    /// The CLI observes exactly one call to its rows seam.
    struct RefusingRows {
        /// Count calls to detect retries after failure.
        calls: std::sync::atomic::AtomicUsize,
        /// Return a known error to verify the CLI preserves it.
        error: ryo_lint::RunError,
    }
    impl RowsUseCase for RefusingRows {
        fn rows(&self, _: ryo_lint::RunRequest) -> Result<ryo_lint::RunReport, ryo_lint::RunError> {
            self.calls.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            Err(self.error.clone())
        }
    }
    let rows = RefusingRows { calls: 0.into(), error: error.clone() };
    assert!(matches!(rows_result(&rows, request), Err(actual) if actual == error));
    assert_eq!(rows.calls.load(std::sync::atomic::Ordering::Relaxed), 1);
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

/// Exercise the two disk and glob inputs independently before the rows service takes ownership.
fn rows_disk<E: LintEnv>(ports: &RowsPorts<E>, root: &ryo_language::RootPath) -> E::DiskCorpus {
    (ports.disk)(root)
}

/// The CLI can compile independent filter lists through its chosen glob adapter (SDK session/entry.rs:303).
fn filters<G: ryo_lint::PathGlobsPort>(
    globs: &G,
    first: &[ryo_lint::Glob],
    other: &[ryo_lint::Glob],
) -> Result<(G::Compiled, G::Compiled), ryo_lint::PathGlobsError> {
    Ok((globs.compile(first)?, globs.compile(other)?))
}
