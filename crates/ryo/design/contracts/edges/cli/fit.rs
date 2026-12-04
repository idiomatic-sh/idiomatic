// Compile probes of edges/cli: the `query run` and `query validate` compositions written against the listings they
// compose, the entry the tools package calls, and the private shapes (mirrored) the command line moves its code into.
use std::marker::PhantomData;
use std::sync::{Arc, Mutex, PoisonError};

use ryo_language::LanguagePort;
use ryo_lint::inbound::use_cases::rows::interface::RowsUseCase;
use ryo_measure::instruments::interface::Instruments;
use ryo_validate::inbound::use_cases::validate::interface::ValidateUseCase;

/// The kernel set both runs hold: the comparisons inside, the kit beside them (ledger L66).
type CliKernels<I> =
    ryo_operators::kernels::service::KernelsService<ryo_operators::compare::service::CompareService<I>, I>;
/// The operators' run the scan and the cross-file use case each hold.
type CliRun<I> = ryo_operators::run::service::RunService<CliKernels<I>, ryo_operators::stops::service::StopsService<I>, I>;
/// The store factory: one `Stores`, cloned to the scan and the population, moved into the cross-file use case.
type CliStores<I> = ryo_store::Stores<ryo_store::domain::column_pool::service::ColumnPoolService, I>;
/// The screen use case the screening pass holds.
type CliScreen<I> = ryo_screen::inbound::use_cases::screen::use_case::ScreenUseCaseImpl<
    ryo_screen::domain::clauses::service::ClausesService<I>,
    ryo_screen::domain::witness_run::service::WitnessRunService<I>,
    I,
>;
/// The screens' preparation: the price and the comparisons it binds globs through (ledger L47).
type CliPrepareScreens<I> = ryo_screen::inbound::use_cases::prepare_screens::use_case::PrepareScreensUseCaseImpl<
    ryo_screen::domain::price::service::PriceService<I>,
    ryo_operators::compare::service::CompareService<I>,
    I,
>;
/// The parse the load holds: ryoql's parse over its syntax.
type CliParse<I> = ryo_ryoql::parse::service::ParseService<ryo_ryoql::syntax::service::SyntaxService<CliSyntax<I>>, I>;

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
    type Prepare = ryo_operators::prepare::service::PrepareService<I>;
    type Instruments = I;
}
/// The bind's marker: the worker's lowering and prepare (owner D1).
struct CliBind<I>(PhantomData<fn() -> I>);
impl<I: Instruments> ryo_programs::bind::service::BindEnv for CliBind<I> {
    type Lower = ryo_plan::lower::service::LowerService<CliLower<I>>;
    type Prepare = ryo_operators::prepare::service::PrepareService<I>;
    type Instruments = I;
}
/// The scan's marker: execute's seven collaborators.
struct CliScan<I>(PhantomData<fn() -> I>);
impl<I: Instruments> ryo_execute::inbound::use_cases::scan::use_case::ScanEnv for CliScan<I> {
    type Stores = CliStores<I>;
    type ScreeningPass = ryo_execute::domain::screening_pass::service::ScreeningPassService<CliScreen<I>, I>;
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
struct CliLint<I, B>(PhantomData<fn() -> (I, B)>);
impl<I: Instruments, B: ryo_cross_file::domain::budget::interface::RuleBudget>
    ryo_lint::inbound::use_cases::lint::use_case::LintEnv for CliLint<I, B>
{
    type Scan = ryo_execute::inbound::use_cases::scan::use_case::ScanUseCaseImpl<CliScan<I>>;
    type Receive = ryo_cross_file::inbound::use_cases::receive::use_case::ReceiveUseCaseImpl<I>;
    type CrossFile = ryo_cross_file::inbound::use_cases::cross_file::use_case::CrossFileUseCaseImpl<CliCrossFile<I, B>>;
    type Spread = ryo_scheduler::inbound::use_cases::spread::use_case::SpreadUseCaseImpl<I>;
    type Instruments = I;
}

/// Finding 1 (every constructor shape): the lowering both edges' compositions build, five collaborators and the kit
/// (mirrors `lower: LowerService::new(` @f4ae3bd802:crates/ryo/cli/src/resources/query/run/composition.rs:23).
fn lower<I: Instruments>(kit: &I) -> ryo_plan::lower::service::LowerService<CliLower<I>> {
    ryo_plan::lower::service::LowerService::new(
        ryo_operators::compare::service::CompareService::new(kit.clone()),
        ryo_relations::catalog::service::CatalogService::default(),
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
/// (mirrors `Ok(_) | Err(ValidateError::Catalog { .. }) => LintError::Unrunnable { id, reason },`
/// @2a207464c:crates/ryo/crates/sdk/src/resources/linter/lint/session/entry.rs:200).
struct CliRefusal<I: Instruments> {
    /// The validate use case `query validate` also composes; asked only for a rule lowering refused (owner D3).
    validate: ryo_validate::inbound::use_cases::validate::use_case::ValidateUseCaseImpl<I>,
}
impl<I: Instruments> ryo_lint::RefusalPort for CliRefusal<I> {
    fn refusal(&self, query: ryo_ryoql::RyoQlQuery, hosted: &[ryo_relations::HostedRelation]) -> ryo_lint::Refusal {
        let whole = ryo_ryoql::QuerySpan {
            start: ryo_ryoql::ByteOffset(0),
            end: ryo_ryoql::ByteOffset(query.root().0.len()),
        };
        let request = ryo_validate::ValidateRequest { observations: Vec::new(), text: query, hosted: hosted.to_vec() };
        match self.validate.validate(request) {
            Ok(_) => ryo_lint::Refusal::Unspanned,
            Err(ryo_validate::ValidateError::Refused { error } | ryo_validate::ValidateError::Uncompilable { error }) => {
                ryo_lint::Refusal::Spanned(error)
            }
            Err(ryo_validate::ValidateError::UnknownKind { reason, origin }) => {
                let error = match origin {
                    ryo_ryoql::Attribution::Located(origin) => ryo_ryoql::CheckError::Located {
                        error: Box::new(ryo_ryoql::CheckError::Invalid { span: origin.span, message: reason }),
                        origin,
                    },
                    ryo_ryoql::Attribution::Unlocated => ryo_ryoql::CheckError::Invalid { span: whole, message: reason },
                };
                ryo_lint::Refusal::Spanned(ryo_ryoql::RefusedQuery::from(error))
            }
        }
    }
}

/// Findings 1, 2 and 4, ledger L24, L39, L45, L47, L51, L55, L66: `query run`'s composition, every service handed the
/// kit through `new`; one scheduler held four times (the caller's, `LintPorts.scheduler`, lint's spread, the cross-file
/// spread); one `Stores` cloned to the scan and the population and moved into the cross-file use case; lint's one
/// keep-nothing adapter (owner D4); the rows edge's per-rule budget `budget` (mirrors
/// `Arc::new(scheduler::factory::rayon(started)),` @f4ae3bd802:crates/ryo/cli/src/resources/query/run/composition.rs:84).
fn query_run<I: Instruments, B: ryo_cross_file::domain::budget::interface::RuleBudget + 'static>(
    languages: ryo_language::Languages,
    scheduler: Arc<dyn ryo_scheduler::SchedulerPort>,
    workers: ryo_scheduler::WorkerCount,
    skipped: ryo_corpus::SkippedDirectories,
    memory: ryo_lint::MemoryBudget,
    budget: B,
    kit: I,
) -> Box<dyn RowsUseCase> {
    let port: Arc<dyn LanguagePort> =
        Arc::new(ryo_language::outbound::language::factory::linked(languages, kit.clone()));
    let stores = CliStores::new(ryo_store::domain::column_pool::service::ColumnPoolService::new(), kit.clone());
    let syntax = ryo_ryoql::syntax::service::SyntaxService::<CliSyntax<I>>::new(kit.clone());
    let load = ryo_programs::load::service::LoadService::<CliLoad<I>>::new(
        ryo_ryoql::parse::service::ParseService::new(syntax, kit.clone()),
        lower(&kit),
        ryo_operators::prepare::service::PrepareService::new(kit.clone()),
        kit.clone(),
    );
    let bind = ryo_programs::bind::service::BindService::<CliBind<I>>::new(
        lower(&kit),
        ryo_operators::prepare::service::PrepareService::new(kit.clone()),
        kit.clone(),
    );
    let run = || {
        CliRun::new(
            CliKernels::new(ryo_operators::compare::service::CompareService::new(kit.clone()), kit.clone()),
            ryo_operators::stops::service::StopsService::new(kit.clone()),
            kit.clone(),
        )
    };
    let screen = CliScreen::new(
        ryo_screen::domain::clauses::service::ClausesService::new(kit.clone()),
        ryo_screen::domain::witness_run::service::WitnessRunService::new(kit.clone()),
        kit.clone(),
    );
    let scan = ryo_execute::inbound::use_cases::scan::use_case::ScanUseCaseImpl::<CliScan<I>>::new(
        ryo_execute::domain::screening_pass::service::ScreeningPassService::new(screen, kit.clone()),
        run(),
        stores.clone(),
        bind,
        CliPrepareScreens::new(
            ryo_screen::domain::price::service::PriceService::new(kit.clone()),
            ryo_operators::compare::service::CompareService::new(kit.clone()),
            kit.clone(),
        ),
        ryo_tree::locate::service::LocateService::new(kit.clone()),
        kit.clone(),
    );
    let population = ryo_cross_file::inbound::use_cases::project_population::use_case::ProjectPopulationUseCaseImpl::new(
        Arc::clone(&port),
        stores.clone(),
        kit.clone(),
    );
    let cross_file =
        ryo_cross_file::inbound::use_cases::cross_file::use_case::CrossFileUseCaseImpl::<CliCrossFile<I, B>>::new(
            Arc::clone(&port),
            stores,
            run(),
            ryo_tree::locate::service::LocateService::new(kit.clone()),
            ryo_cross_file::domain::spread::service::SpreadService::new(Arc::clone(&scheduler), workers, kit.clone()),
            budget,
            kit.clone(),
        );
    let corpus_kit = kit.clone();
    let given_kit = kit.clone();
    let ports = ryo_lint::inbound::use_cases::lint::use_case::LintPorts::<CliLint<I, B>> {
        languages: Arc::clone(&port),
        load: Arc::new(ryo_lint::outbound::load::factory::programs(load)),
        population: Arc::new(population),
        scan,
        receive: ryo_cross_file::inbound::use_cases::receive::use_case::ReceiveUseCaseImpl::new(kit.clone()),
        cross_file,
        disk_corpus: Box::new(move |root: &ryo_language::RootPath, given: Vec<ryo_corpus::CorpusFile>| {
            let corpus: Box<dyn ryo_corpus::outbound::corpus::interface::CorpusPort> =
                Box::new(ryo_corpus::outbound::corpus::factory::ignore(
                    ryo_language::RootPath(root.0.clone()),
                    given,
                    ryo_corpus::SkippedDirectories(skipped.0.clone()),
                    corpus_kit.clone(),
                ));
            corpus
        }),
        given_corpus: Box::new(move |given: Vec<ryo_corpus::CorpusFile>| {
            let corpus: Box<dyn ryo_corpus::outbound::corpus::interface::CorpusPort> =
                Box::new(ryo_corpus::outbound::corpus::factory::memory(
                    given,
                    ryo_language::GivenProjectInventory::default(),
                    given_kit.clone(),
                ));
            corpus
        }),
        globs: Arc::new(ryo_lint::outbound::path_globs::factory::globset()),
        kept_run: Arc::new(ryo_lint::outbound::kept_run::factory::off()),
        session_report: Arc::new(ryo_lint::outbound::session_report::factory::off()),
        refusal: Arc::new(CliRefusal { validate: validate(Arc::clone(&port), &kit) }),
        spread: ryo_scheduler::inbound::use_cases::spread::use_case::SpreadUseCaseImpl::new(
            Arc::clone(&scheduler),
            workers,
            kit.clone(),
        ),
        scheduler,
        workers,
        instruments: kit,
    };
    Box::new(ryo_lint::inbound::use_cases::rows::use_case::RowsUseCaseImpl::new(
        ryo_lint::inbound::use_cases::rows::use_case::RowsPorts {
            lint: ports,
            memory: Arc::new(ryo_lint::outbound::memory::factory::sysinfo(memory)),
        },
    ))
}

/// Ledger L53 (consumer): the one language list built once, each language handed the kit, a bad fixed-name set
/// answered as an error (mirrors `pub(crate) fn linked() -> impl LanguagePort {`
/// @2a207464c:crates/ryo/cli/src/languages.rs:25).
fn connections<I: Instruments>(kit: &I) -> Result<ryo_language::Languages, ryo_language::FixedNamesError> {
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

/// Findings 1, 4 and 8: the pool (`WorkersToStartUseCaseImpl`, one `rayon` scheduler), the languages built once and a
/// failed build worded `language: <error>`, then `query run` composed and called once (mirrors
/// `ryo_values::domain::runs::service::workers_to_start(` @2a207464c:crates/ryo/cli/src/resources/query/run/command.rs:41).
fn run_query<I: Instruments>(
    machine: ryo_scheduler::WorkerCount,
    request: ryo_lint::RunRequest,
    bytes: std::num::NonZeroU64,
    kit: I,
) -> Result<ryo_lint::RunReport, String> {
    use ryo_scheduler::inbound::use_cases::workers_to_start::interface::WorkersToStartUseCase as _;
    let workers = ryo_scheduler::inbound::use_cases::workers_to_start::use_case::WorkersToStartUseCaseImpl::new(
        machine,
        kit.clone(),
    )
    .workers_to_start(ryo_scheduler::WorkersAsked(0));
    let scheduler: Arc<dyn ryo_scheduler::SchedulerPort> =
        Arc::new(ryo_scheduler::outbound::scheduler::factory::rayon(workers, kit.clone()));
    let languages = connections(&kit).map_err(|error| format!("language: {error}"))?;
    let budget = ryo_lint::outbound::budget::factory::resident_memory(ryo_lint::outbound::memory::factory::sysinfo(
        ryo_lint::MemoryBudget::Bytes(bytes),
    ));
    let several = if request.queries.len() > 1 { ryo_lint::QueryPlurality::Several } else { ryo_lint::QueryPlurality::One };
    let rows = query_run(
        languages,
        scheduler,
        workers,
        ryo_corpus::SkippedDirectories(Vec::new()),
        ryo_lint::MemoryBudget::Bytes(bytes),
        budget,
        kit,
    );
    rows.rows(request).map_err(|error| ryo_lint::RunError::from_lint(error, several).to_string())
}

/// Ledger L48 (proof) and finding 6: the entry the tools package's `ryo-profile` calls with a real kit and the arguments
/// less its own `--tool <name>` (mirrors `ryo_cli::resources::run(here, machine)` @2a207464c:crates/ryo/cli/src/main.rs:41).
fn entry(here: ryo_language::RootPath, machine: ryo_scheduler::WorkerCount, args: Vec<std::ffi::OsString>) {
    let _ = ryo_cli::resources::run(here, machine, ryo_cli::resources::CommandLine(args), ryo_measure::InstrumentsOff::new());
}

/// Finding 5 and ledger L58: `LintError` is exhaustive, so a remedy names all 16 variants and needs no wildcard
/// (mirrors `impl Remedy for ryo_core::inbound::use_cases::lint::errors::LintError {`
/// @2a207464c:crates/ryo/cli/src/outcome/remedy.rs:71).
fn lint_next(error: &ryo_lint::LintError) -> &'static str {
    match error {
        ryo_lint::LintError::Rule { .. } | ryo_lint::LintError::MissingParameter { .. } => "fix the query",
        ryo_lint::LintError::ObservationBindings { .. } => "fix the bindings",
        ryo_lint::LintError::Io { .. } | ryo_lint::LintError::PathNotText { .. } => "fix the root",
        ryo_lint::LintError::TooLarge { .. } | ryo_lint::LintError::MemoryBudgetExceeded { .. } => "raise the budget",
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

/// Ledger L54 (proof) and finding 10: the failure `query run` prints is lint's mapping and lint's wording (mirrors
/// `pub(super) fn error(error: LintError, several: bool) -> RunError {`
/// @2a207464c:crates/ryo/crates/sdk/src/resources/query/run/schemas.rs:50).
fn mapped(error: ryo_lint::LintError) -> ryo_lint::RunError {
    ryo_lint::RunError::from_lint(error, ryo_lint::QueryPlurality::One)
}

/// Ledger L53 (proof): a language's fixed-name fault has a printed form (mirrors `Self::Language { .. } => Next::Report,`
/// @2a207464c:crates/ryo/cli/src/outcome/remedy.rs:110).
fn fixed(error: &ryo_language::FixedNamesError) -> String {
    error.to_string()
}

/// Ledger L28 (proof): `query validate` prints the refusal's own text (mirrors `#[error("{0}")]`
/// @2a207464c:crates/ryo/cli/src/resources/query/run/schemas.rs:11).
fn refused(error: &ryo_ryoql::RefusedQuery) -> String {
    error.to_string()
}

/// Ledger L24 (proof): the cross-file run reads each rule's own load-time plan (mirrors `plan: Arc::clone(&program.plan),`
/// @2a207464c:crates/ryo/crates/executor/src/check_session/replay/batch.rs:782).
fn rule_plan(programs: &ryo_programs::Programs, rule: ryo_operators::RuleOrdinal) -> usize {
    programs.plan(rule).demands().len() + programs.hosted(rule).len()
}

/// Ledger L39 (proof): the cross-file spread and lint's spread take the same `WorkerCount`, which is `Copy` (mirrors
/// `let _budget = finish::PoolBudget::for_workers(shards.len());` @2a207464c:crates/ryo/crates/executor/src/check_session/worker.rs:194).
fn same_count(count: ryo_scheduler::WorkerCount) -> (ryo_scheduler::WorkerCount, ryo_scheduler::WorkerCount) {
    (count, count)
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

/// Ledger L66 (proof): the prepare takes the kit alone (mirrors `service: ValidateUseCaseImpl::new(`
/// @2a207464c:crates/ryo/cli/src/resources/query/validate/composition.rs:33).
fn prepare() -> ryo_operators::prepare::service::PrepareService<ryo_measure::InstrumentsOff> {
    ryo_operators::prepare::service::PrepareService::new(ryo_measure::InstrumentsOff::new())
}

/// Ledger L76 (proof): the lowering's worker rules and a clonable check error (mirrors `LintError::Rule { id, error } =>`
/// @2a207464c:crates/ryo/crates/sdk/src/resources/query/run/schemas.rs:52).
fn worker_rules(rules: &[ryo_plan::WorkerRule], error: &ryo_ryoql::CheckError) -> (usize, ryo_ryoql::CheckError) {
    (rules.len(), error.clone())
}

/// Ledger L45 (proof, as lint's fixed listing answers it): lint asks its kept-run port on every call and holds no
/// branch on the adapter (mirrors `let linter = sdk::Linter::new(languages, pool.clone(), sdk::Cache::None);`
/// @2a207464c:crates/ryo/crates/sdk/src/resources/query/run/entry.rs:69).
fn kept(
    port: &dyn ryo_lint::KeptRunPort,
    inputs: &ryo_lint::ScopeInputs,
) -> Result<ryo_lint::KeptLookup, ryo_cache::CacheError> {
    port.lookup(inputs)
}

/// What the private `Encoded` is: an answer's text and its JSON, object safe (mirror of the listed
/// `ryo_cli::output::Encoded`, which a test target cannot reach).
trait Answer: std::fmt::Display {
    /// Writes the answer's JSON.
    fn json(&self, to: &mut dyn std::io::Write) -> std::io::Result<()>;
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
        self.line.lock().unwrap_or_else(PoisonError::into_inner).clear();
    }
}
/// The private `Render`'s shape: object safe, `Send + Sync`, holding the run's slot (mirror).
trait Printing: Send + Sync {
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
    fn answer(&self, answer: &dyn Answer) -> std::io::Result<()> {
        self.settle();
        answer.json(&mut *self.out.lock().unwrap_or_else(PoisonError::into_inner))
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
    fn on_event(&self, _event: &tracing::Event<'_>, _context: tracing_subscriber::layer::Context<'_, S>) {
        self.slot.line.lock().unwrap_or_else(PoisonError::into_inner).push(String::from("checking"));
    }
}

/// Findings 9 and 12: a JSON answer is written through the render (`Encoded::json`), the render tells `written` that
/// the document is whole, and the progress line lives in a slot the layer and the render share (mirrors
/// `if format != Format::Json {` @2a207464c:crates/ryo/cli/src/output.rs:165 and
/// `static PROGRESS: std::sync::Mutex<Option<indicatif::ProgressBar>> = std::sync::Mutex::new(None);`
/// @2a207464c:crates/ryo/cli/src/output/progress.rs:12).
fn printed(answer: &dyn Answer) -> (Box<dyn Printing>, Progress, bool) {
    let slot = Slot::default();
    let render: Box<dyn Printing> = Box::new(JsonPrinting { out: Mutex::new(Vec::new()), slot: slot.clone() });
    let whole = matches!(render.document(), Document::Whole) && render.answer(answer).is_ok();
    (render, Progress { slot }, whole)
}
