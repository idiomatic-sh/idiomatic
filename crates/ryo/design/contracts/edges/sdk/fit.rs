// Compile probes of edges/sdk: its listed interface used the way the moved code uses it, and its composition (sheet 5r)
// written over the listings of the crates it composes, with the SDK's own marker names, each generic over the kit.
use std::collections::BTreeSet;
use std::marker::PhantomData;
use std::path::{Component, Path, PathBuf};
use std::sync::{Arc, Mutex};

use ryo::linter::cache::KeptRun;
use ryo_cross_file::domain::budget::interface::RuleBudget;
use ryo_lint::inbound::use_cases::lint::interface::LintUseCase;
use ryo_lint::inbound::use_cases::lint::use_case::{LintEnv, LintPorts, LintUseCaseImpl};
use ryo_lint::inbound::use_cases::rows::interface::RowsUseCase;
use ryo_lint::{KeptLookup, KeptRound, KeptRunPort, ScopeInputs, SessionReportPort};
use ryo_measure::instruments::interface::Instruments;
use ryo_measure::instruments::types::{PointName, RowsIn, RowsOut};
use ryo_validate::inbound::use_cases::validate::interface::ValidateUseCase;
use ryo_validate::inbound::use_cases::validate::use_case::{ValidatePorts, ValidateUseCaseImpl};

/// The operator catalog over the kit.
type Ops<K> = ryo_operators::operator_catalog::service::OperatorCatalogService<K>;
/// The comparisons over the kit.
type Cmp<K> = ryo_operators::compare::service::CompareService<K>;
/// The kernel set, holding the comparisons it binds tests through (ledger L66).
type Kn<K> = ryo_operators::kernels::service::KernelsService<Cmp<K>, K>;
/// The node-graph preparation, holding only the kit (ledger L66).
type Prep<K> = ryo_operators::prepare::service::PrepareService<K>;
/// The operators' run over the kernel set and the stops.
type RunS<K> = ryo_operators::run::service::RunService<Kn<K>, ryo_operators::stops::service::StopsService<K>, K>;
/// The store's column pool.
type Pool = ryo_store::domain::column_pool::service::ColumnPoolService;
/// The store factory handed to the scan, the population and the cross-file run.
type Stores<K> = ryo_store::Stores<Pool, K>;
/// The screen's two passes.
type Screen<K> = ryo_screen::inbound::use_cases::screen::use_case::ScreenUseCaseImpl<
    ryo_screen::domain::clauses::service::ClausesService<K>,
    ryo_screen::domain::witness_run::service::WitnessRunService<K>,
    K,
>;
/// The screens' preparation over the price and the comparisons its globs are bound through (ledger L47).
type Prices<K> = ryo_screen::inbound::use_cases::prepare_screens::use_case::PrepareScreensUseCaseImpl<
    ryo_screen::domain::price::service::PriceService<K>,
    Cmp<K>,
    K,
>;

/// Finding 4, ledger L29: the parser's environment holds only the kit (the parser reads no operator word; mirrors
/// `pub(crate) fn parse_query(text: &str) -> Result<Program, ParseError>`
/// @2a207464c:crates/ryo/crates/query_language/src/domain/syntax/service.rs:280).
struct SdkSyntax<K>(PhantomData<fn() -> K>);
impl<K: Instruments> ryo_ryoql::syntax::service::SyntaxEnv for SdkSyntax<K> {
    type Instruments = K;
}
/// Finding 4: lowering's environment as plan lists it (six parts).
struct SdkLower<K>(PhantomData<fn() -> K>);
impl<K: Instruments> ryo_plan::lower::service::LowerEnv for SdkLower<K> {
    type Compare = Cmp<K>;
    type Catalog = ryo_relations::CatalogService;
    type Operators = Ops<K>;
    type Passes = ryo_plan::passes::service::PassesService<K>;
    type Partition = ryo_plan::partition::service::PartitionService<K>;
    type Instruments = K;
}
/// Finding 4, ledger L24: the load's environment carries the preparation of each rule's own load-time plan (mirrors
/// `let plan = prepare(&lowered)?;` @2a207464c:crates/ryo/crates/executor/src/check_session/lower.rs:203).
struct SdkLoad<K>(PhantomData<fn() -> K>);
impl<K: Instruments> ryo_programs::load::service::LoadEnv for SdkLoad<K> {
    type Parse = ryo_ryoql::parse::service::ParseService<ryo_ryoql::syntax::service::SyntaxService<SdkSyntax<K>>, K>;
    type Lower = ryo_plan::lower::service::LowerService<SdkLower<K>>;
    type Prepare = Prep<K>;
    type Instruments = K;
}
/// Finding 4, ledger L29: the front checks' environment holds the operator catalog (mirrors
/// `operator_named(name)` @2a207464c:crates/ryo/crates/query_language/src/domain/validation/service.rs:256).
struct SdkCheck<K>(PhantomData<fn() -> K>);
impl<K: Instruments> ryo_ryoql::check::service::CheckEnv for SdkCheck<K> {
    type Syntax = ryo_ryoql::syntax::service::SyntaxService<SdkSyntax<K>>;
    type Catalog = ryo_relations::CatalogService;
    type Operators = Ops<K>;
    type Instruments = K;
}
/// Finding 4: the worker's binding environment.
struct SdkBind<K>(PhantomData<fn() -> K>);
impl<K: Instruments> ryo_programs::bind::service::BindEnv for SdkBind<K> {
    type Lower = ryo_plan::lower::service::LowerService<SdkLower<K>>;
    type Prepare = Prep<K>;
    type Instruments = K;
}
/// Finding 4: the scan's environment as execute lists it (seven parts).
struct SdkScan<K>(PhantomData<fn() -> K>);
impl<K: Instruments> ryo_execute::inbound::use_cases::scan::use_case::ScanEnv for SdkScan<K> {
    type Stores = Stores<K>;
    type ScreeningPass = ryo_execute::domain::screening_pass::service::ScreeningPassService<Screen<K>, K>;
    type Run = RunS<K>;
    type Bind = ryo_programs::bind::service::BindService<SdkBind<K>>;
    type PrepareScreens = Prices<K>;
    type Locate = ryo_tree::LocateService<K>;
    type Instruments = K;
}
/// Finding 5: the cross-file environment, generic over the budget: `UnboundedBudget` behind `Linter::new`, lint's
/// `resident_memory` (an opaque `impl RuleBudget` no environment can name, so the marker takes it as a parameter) behind
/// `query::run` (mirrors `budget: MemoryBudget` handed to the rows answer only
/// @2a207464c:crates/ryo/crates/sdk/src/resources/linter/lint/rows.rs:29).
struct SdkCrossFile<K, B>(PhantomData<fn() -> (K, B)>);
impl<K: Instruments, B: RuleBudget + 'static> ryo_cross_file::inbound::use_cases::cross_file::use_case::CrossFileEnv
    for SdkCrossFile<K, B>
{
    type Stores = Stores<K>;
    type Run = RunS<K>;
    type Locate = ryo_tree::LocateService<K>;
    type Spread = ryo_cross_file::domain::spread::service::SpreadService<K>;
    type Budget = B;
    type Instruments = K;
}
/// Finding 4, ledger L51: lint's environment, the spread use case generic over the kit.
struct SdkLint<K, B>(PhantomData<fn() -> (K, B)>);
impl<K: Instruments, B: RuleBudget + 'static> LintEnv for SdkLint<K, B> {
    type Scan = ryo_execute::inbound::use_cases::scan::use_case::ScanUseCaseImpl<SdkScan<K>>;
    type Receive = ryo_cross_file::inbound::use_cases::receive::use_case::ReceiveUseCaseImpl<K>;
    type CrossFile = ryo_cross_file::inbound::use_cases::cross_file::use_case::CrossFileUseCaseImpl<SdkCrossFile<K, B>>;
    type Spread = ryo_scheduler::inbound::use_cases::spread::use_case::SpreadUseCaseImpl<K>;
    type Instruments = K;
}

/// The SDK's two points (finding 3), private, named as build 139's `lint` and composition were.
#[derive(Clone, Copy)]
enum SdkPoint {
    /// Around the composition in `Linter::new` and `Linter::instrumented`.
    LinterNew,
    /// Around one `Linter::lint` call.
    LinterLint,
}
impl From<SdkPoint> for PointName {
    fn from(point: SdkPoint) -> Self {
        match point {
            SdkPoint::LinterNew => PointName("sdk.linter.new"),
            SdkPoint::LinterLint => PointName("sdk.linter.lint"),
        }
    }
}

/// Finding 3, ledger L49: the one field of `Linter` is `Box<dyn LintUseCase>` over this, which reaches the kit without a
/// generic `Linter`; an empty round answers before any work (mirrors `if requests.is_empty() { return Vec::new(); }`
/// @2a207464c:crates/ryo/crates/sdk/src/resources/linter/lint/entry.rs:32).
struct Measured<U, K> {
    /// The composed lint use case.
    inner: U,
    /// The kit the point is entered on.
    kit: K,
}
impl<U: LintUseCase, K: Instruments> LintUseCase for Measured<U, K> {
    fn lint(&self, requests: Vec<ryo::linter::LintRequest>) -> Vec<Result<ryo::linter::LintReport, ryo::linter::LintError>> {
        if requests.is_empty() {
            return Vec::new();
        }
        let asked = RowsIn(u64::try_from(requests.len()).unwrap_or(u64::MAX));
        let start = self.kit.enter(SdkPoint::LinterLint.into());
        let answers = self.inner.lint(requests);
        self.kit.leave(start, asked, RowsOut(u64::try_from(answers.len()).unwrap_or(u64::MAX)));
        answers
    }
}

/// Finding 1: build 139's walk skip of the store's own directory, moved into `cache::at`'s adapter (mirrors
/// `if let Cache::At(directory) = &engine.cache && let Some(skip) = store_skip(directory, &request.root)`
/// @2a207464c:crates/ryo/crates/sdk/src/resources/linter/lint/walk.rs:31-36; `normalized`, `store_skip`, `SKIP_SEPARATOR` :64-113).
fn normalized(path: &Path) -> Option<PathBuf> {
    let absolute = std::path::absolute(path).ok()?;
    let mut parts = PathBuf::new();
    for part in absolute.components() {
        match part {
            Component::ParentDir => {
                let _popped = parts.pop();
            }
            Component::CurDir => {}
            kept @ (Component::Prefix(_) | Component::RootDir | Component::Normal(_)) => parts.push(kept),
        }
    }
    Some(parts)
}
/// Finding 1: the skip for the store's directory beneath `root`, written from `./` with `/`, as the walk reads it.
fn store_skip(store: &Path, root: &Path) -> Option<Box<str>> {
    let (store, root) = (normalized(store)?, normalized(root)?);
    let beneath = store.strip_prefix(root).ok()?;
    if beneath.as_os_str().is_empty() {
        return None;
    }
    let mut skip = String::from(".");
    for part in beneath.components() {
        skip.push('/');
        skip.push_str(&part.as_os_str().to_string_lossy());
    }
    Some(skip.into())
}

/// Finding 1 (the SDK's own trait implemented by an adapter): `cache::at`'s store, lint's cached port over the cache's
/// `file`, with the directory it keeps in, so `skipped` answers the walk's skip for each request's root.
struct AtStore<P> {
    /// Lint's cached kept-run port over the cache's `file`.
    port: P,
    /// Where the store keeps, as the caller named it.
    directory: PathBuf,
}
impl<P: KeptRunPort> KeptRunPort for AtStore<P> {
    fn lookup(&self, inputs: &ScopeInputs) -> Result<KeptLookup, ryo_cache::CacheError> {
        self.port.lookup(inputs)
    }
    fn keep(&self, round: KeptRound) {
        self.port.keep(round);
    }
}
impl<P: KeptRunPort> KeptRun for AtStore<P> {
    fn skipped(&self, root: &ryo_language::RootPath) -> ryo_corpus::SkippedDirectories {
        ryo_corpus::SkippedDirectories(store_skip(&self.directory, Path::new(&*root.0)).into_iter().collect())
    }
}
/// Finding 10, ledger L57 with L79 (proof): `cache::at` takes the build identity from the cache and answers its error where
/// the store is composed (mirrors `let exe = std::env::current_exe()?;`
/// @2a207464c:crates/ryo/crates/executor/src/check_session/replay/stored.rs:447).
fn at(directory: PathBuf) -> Result<AtStore<impl KeptRunPort>, ryo_cache::CacheError> {
    let build = ryo_cache::outbound::cache::factory::running_build()?;
    let location = ryo_cache::CacheLocation {
        directory: ryo_cache::CacheDirectory(directory.to_string_lossy().into()),
        build,
    };
    let file = ryo_cache::outbound::cache::factory::file(location, ryo_measure::instruments::service::InstrumentsOff::new());
    Ok(AtStore { port: ryo_lint::outbound::kept_run::factory::cached(file), directory })
}
/// Owner D4, ledger L45: `cache::memory()` reuses within the process; nothing to skip.
struct MemoryStore<P> {
    /// Lint's cached kept-run port over the cache's `memory`.
    port: P,
}
impl<P: KeptRunPort> KeptRunPort for MemoryStore<P> {
    fn lookup(&self, inputs: &ScopeInputs) -> Result<KeptLookup, ryo_cache::CacheError> {
        self.port.lookup(inputs)
    }
    fn keep(&self, round: KeptRound) {
        self.port.keep(round);
    }
}
impl<P: KeptRunPort> KeptRun for MemoryStore<P> {
    fn skipped(&self, _root: &ryo_language::RootPath) -> ryo_corpus::SkippedDirectories {
        ryo_corpus::SkippedDirectories(Vec::new())
    }
}
/// Owner D4, ledger L45: the in-process store.
fn memory() -> MemoryStore<impl KeptRunPort> {
    let store = ryo_cache::outbound::cache::factory::memory(ryo_measure::instruments::service::InstrumentsOff::new());
    MemoryStore { port: ryo_lint::outbound::kept_run::factory::cached(store) }
}
/// Finding 1 (an implementer with realistic fields): a caller's own store, kept in a map behind a lock.
struct CallersStore {
    /// The scopes it holds, by the rules' text.
    kept: Mutex<Vec<KeptRound>>,
    /// The directory it keeps in, beneath every root it is used with.
    directory: Arc<str>,
}
impl KeptRunPort for CallersStore {
    fn lookup(&self, _inputs: &ScopeInputs) -> Result<KeptLookup, ryo_cache::CacheError> {
        Ok(KeptLookup::Missing)
    }
    fn keep(&self, round: KeptRound) {
        if let Ok(mut kept) = self.kept.lock() {
            kept.push(round);
        }
    }
}
impl KeptRun for CallersStore {
    fn skipped(&self, _root: &ryo_language::RootPath) -> ryo_corpus::SkippedDirectories {
        ryo_corpus::SkippedDirectories(vec![Box::from(&*self.directory)])
    }
}

/// Ledger L87 (requests/validate.md V2): every validate refusal is `LintError::Rule`, as build 139 (mirrors
/// `Ok(_) | Err(ValidateError::Catalog { .. }) => Unrunnable { id, reason }`, `Err(error) => LintError::Rule { id, error }`
/// @2a207464c:crates/ryo/crates/sdk/src/resources/linter/lint/session/entry.rs:200-203); an `UnknownKind` is spanned as
/// build 139's SDK printed it (query/validate/schemas.rs:229-260).
struct SdkRefusal<V>(V);
impl<V: ValidateUseCase> ryo_lint::RefusalPort for SdkRefusal<V> {
    fn refusal(&self, query: ryo_ryoql::RyoQlQuery, hosted: &[ryo_relations::HostedRelation]) -> ryo_lint::Refusal {
        let whole = ryo_ryoql::QuerySpan { start: ryo_ryoql::ByteOffset(0), end: ryo_ryoql::ByteOffset(query.root().0.len()) };
        let request = ryo::query::ValidateRequest { observations: Vec::new(), text: query, hosted: hosted.to_vec() };
        match self.0.validate(request) {
            Err(ryo::query::ValidateError::Refused { error } | ryo::query::ValidateError::Uncompilable { error }) => {
                ryo_lint::Refusal::Spanned(error)
            }
            Err(ryo::query::ValidateError::UnknownKind { reason, origin }) => {
                let invalid = |span| ryo_ryoql::CheckError::Invalid { span, message: reason.clone() };
                // located only outside the root text (a module, or a trace), as schemas.rs:248-262; else the whole text
                let root = ryo_ryoql::QuerySourceId::from(ryo::query::QueryView("<query>"));
                let error = match origin {
                    ryo::query::Attribution::Located(origin) if origin.source_id != root || !origin.trace.sites().is_empty() => {
                        ryo_ryoql::CheckError::Located { error: Box::new(invalid(origin.span)), origin }
                    }
                    ryo::query::Attribution::Located(_) | ryo::query::Attribution::Unlocated => invalid(whole),
                };
                ryo_lint::Refusal::Spanned(ryo::query::RefusedQuery::from(error))
            }
            Ok(_) => ryo_lint::Refusal::Unspanned,
        }
    }
}

/// Finding 4: lowering, composed as plan lists its `new` (six arguments).
fn lower_service<K: Instruments>(kit: &K) -> ryo_plan::lower::service::LowerService<SdkLower<K>> {
    ryo_plan::lower::service::LowerService::new(
        Cmp::new(kit.clone()),
        ryo_relations::CatalogService::default(),
        Ops::new(kit.clone()),
        ryo_plan::passes::service::PassesService::new(kit.clone()),
        ryo_plan::partition::service::PartitionService::new(kit.clone()),
        kit.clone(),
    )
}
/// Ledger L66: the run over the kernel set that holds the comparisons.
fn run_service<K: Instruments>(kit: &K) -> RunS<K> {
    RunS::new(Kn::new(Cmp::new(kit.clone()), kit.clone()), ryo_operators::stops::service::StopsService::new(kit.clone()), kit.clone())
}
/// Finding 4, ledger L29: `query::validate`'s composition and the refusal port's (mirrors
/// `match validate(linked, ValidateRequest { query, hosted, observations: Vec::new() })`
/// @2a207464c:crates/ryo/crates/sdk/src/resources/linter/lint/session/entry.rs:200).
fn compose_validate<K: Instruments>(language: Arc<dyn ryo_language::LanguagePort>, kit: K) -> ValidateUseCaseImpl<K> {
    let syntax = ryo_ryoql::syntax::service::SyntaxService::<SdkSyntax<K>>::new(kit.clone());
    let check = ryo_ryoql::check::service::CheckService::<SdkCheck<K>>::new(
        syntax,
        ryo_relations::CatalogService::default(),
        Ops::new(kit.clone()),
        kit.clone(),
    );
    ValidateUseCaseImpl::new(ValidatePorts {
        check: Arc::new(ryo_validate::outbound::check::factory::ryoql(check)),
        judge: Arc::new(ryo_validate::outbound::judge::factory::plan(lower_service(&kit))),
        language,
        instruments: kit,
    })
}

/// Findings 1, 4 and 5, ledgers L24, L39, L47, L51, L55, L66: `Linter::new`'s composition, every constructor as its
/// listing has it, generic over the kit and the cross-file budget (mirrors `build_engine(languages, pool, cache)`
/// @2a207464c:crates/ryo/crates/sdk/src/resources/linter/lint/composition.rs:17).
fn compose<K: Instruments, B: RuleBudget + 'static, C: KeptRun + 'static>(
    languages: ryo_language::Languages,
    scheduler: Arc<dyn ryo_scheduler::SchedulerPort>,
    workers: ryo_scheduler::WorkerCount,
    kept: C,
    budget: B,
    report: Arc<dyn SessionReportPort>,
    kit: K,
) -> LintPorts<SdkLint<K, B>> {
    let skips: Vec<Box<str>> = languages.skipped().into_keys().map(|directory| Box::from(directory.0)).collect();
    let port: Arc<dyn ryo_language::LanguagePort> =
        Arc::new(ryo_language::outbound::language::factory::linked(languages, kit.clone()));
    let stores = Stores::<K>::new(Pool::new(), kit.clone());
    let syntax = ryo_ryoql::syntax::service::SyntaxService::<SdkSyntax<K>>::new(kit.clone());
    let load = ryo_programs::load::service::LoadService::<SdkLoad<K>>::new(
        ryo_ryoql::parse::service::ParseService::new(syntax, kit.clone()),
        lower_service(&kit),
        Prep::new(kit.clone()),
        kit.clone(),
    );
    let bind = ryo_programs::bind::service::BindService::<SdkBind<K>>::new(lower_service(&kit), Prep::new(kit.clone()), kit.clone());
    let screen = Screen::new(
        ryo_screen::domain::clauses::service::ClausesService::new(kit.clone()),
        ryo_screen::domain::witness_run::service::WitnessRunService::new(kit.clone()),
        kit.clone(),
    );
    let scan = ryo_execute::inbound::use_cases::scan::use_case::ScanUseCaseImpl::<SdkScan<K>>::new(
        ryo_execute::domain::screening_pass::service::ScreeningPassService::new(screen, kit.clone()),
        run_service(&kit),
        stores.clone(),
        bind,
        Prices::new(ryo_screen::domain::price::service::PriceService::new(kit.clone()), Cmp::new(kit.clone()), kit.clone()),
        ryo_tree::LocateService::new(kit.clone()),
        kit.clone(),
    );
    let population = ryo_cross_file::inbound::use_cases::project_population::use_case::ProjectPopulationUseCaseImpl::new(
        Arc::clone(&port),
        stores.clone(),
        kit.clone(),
    );
    let cross_file = ryo_cross_file::inbound::use_cases::cross_file::use_case::CrossFileUseCaseImpl::<SdkCrossFile<K, B>>::new(
        Arc::clone(&port),
        stores,
        run_service(&kit),
        ryo_tree::LocateService::new(kit.clone()),
        ryo_cross_file::domain::spread::service::SpreadService::new(Arc::clone(&scheduler), workers, kit.clone()),
        budget,
        kit.clone(),
    );
    let kept = Arc::new(kept);
    let walked = Arc::clone(&kept);
    let disk_kit = kit.clone();
    let given_kit = kit.clone();
    LintPorts {
        languages: Arc::clone(&port),
        load: Arc::new(ryo_lint::outbound::load::factory::programs(load)),
        population: Arc::new(population),
        scan,
        receive: ryo_cross_file::inbound::use_cases::receive::use_case::ReceiveUseCaseImpl::new(kit.clone()),
        cross_file,
        disk_corpus: Box::new(
            move |root: &ryo_language::RootPath,
                  given: Vec<ryo_corpus::CorpusFile>|
                  -> Box<dyn ryo_corpus::outbound::corpus::interface::CorpusPort> {
                let mut skipped = ryo_corpus::SkippedDirectories(skips.clone());
                skipped.0.extend(walked.skipped(root).0);
                Box::new(ryo_corpus::outbound::corpus::factory::ignore(
                    ryo_language::RootPath(root.0.clone()),
                    given,
                    skipped,
                    disk_kit.clone(),
                ))
            },
        ),
        given_corpus: Box::new(
            move |given: Vec<ryo_corpus::CorpusFile>| -> Box<dyn ryo_corpus::outbound::corpus::interface::CorpusPort> {
                Box::new(ryo_corpus::outbound::corpus::factory::memory(
                    given,
                    ryo_language::GivenProjectInventory::default(),
                    given_kit.clone(),
                ))
            },
        ),
        globs: Arc::new(ryo_lint::outbound::path_globs::factory::globset()),
        kept_run: kept,
        session_report: report,
        refusal: Arc::new(SdkRefusal(compose_validate(port, kit.clone()))),
        spread: ryo_scheduler::inbound::use_cases::spread::use_case::SpreadUseCaseImpl::new(Arc::clone(&scheduler), workers, kit.clone()),
        scheduler,
        workers,
        instruments: kit,
    }
}

/// Findings 2 and 3, ledger L1 and L49: `Linter::instrumented`'s composition boxes the use case over the caller's kit,
/// which `Instruments` makes `'static`, entering `sdk.linter.new` around it.
fn instrumented<K: Instruments, C: KeptRun + 'static, R: SessionReportPort + 'static>(
    languages: ryo_language::Languages,
    scheduler: Arc<dyn ryo_scheduler::SchedulerPort>,
    workers: ryo_scheduler::WorkerCount,
    kept: C,
    kit: K,
    report: R,
) -> Box<dyn LintUseCase> {
    let start = kit.enter(SdkPoint::LinterNew.into());
    let budget = ryo_cross_file::domain::budget::service::UnboundedBudget::new();
    let ports = compose(languages, scheduler, workers, kept, budget, Arc::new(report), kit.clone());
    let inner = LintUseCaseImpl::new(ports);
    kit.leave(start, RowsIn(0), RowsOut(0));
    Box::new(Measured { inner, kit })
}
/// Owner D4, D6: `Linter::new` is `instrumented` with `InstrumentsOff` and `report::off()`.
fn new<C: KeptRun + 'static>(
    languages: ryo_language::Languages,
    scheduler: Arc<dyn ryo_scheduler::SchedulerPort>,
    workers: ryo_scheduler::WorkerCount,
    kept: C,
) -> Box<dyn LintUseCase> {
    let report = ryo_lint::outbound::session_report::factory::off();
    instrumented(languages, scheduler, workers, kept, ryo::linter::InstrumentsOff::new(), report)
}

/// Finding 5, ledger L55: `query::run` composes lint's resident-memory budget into the cross-file run and the same memory
/// port into the rows use case; one call, so it keeps nothing (owner D4) (mirrors
/// `sdk::lint::rows::answer(&linter, lint, .., memory)` @2a207464c:crates/ryo/crates/sdk/src/resources/query/run/entry.rs:70).
fn rows(
    languages: ryo_language::Languages,
    scheduler: Arc<dyn ryo_scheduler::SchedulerPort>,
    workers: ryo_scheduler::WorkerCount,
    memory: ryo::linter::MemoryBudget,
) -> Box<dyn RowsUseCase> {
    let kit = ryo::linter::InstrumentsOff::new();
    // lint lists `MemoryBudget` with no derives (build 139's derived `Clone, Copy`; requests/sdk.md R-SDK-3): one value per port
    let again = match &memory {
        ryo::linter::MemoryBudget::Bytes(bytes) => ryo::linter::MemoryBudget::Bytes(*bytes),
        ryo::linter::MemoryBudget::Machine => ryo::linter::MemoryBudget::Machine,
    };
    let budget = ryo_lint::outbound::budget::factory::resident_memory(ryo_lint::outbound::memory::factory::sysinfo(again));
    let report: Arc<dyn SessionReportPort> = Arc::new(ryo_lint::outbound::session_report::factory::off());
    let lint = compose(languages, scheduler, workers, ryo::linter::cache::off(), budget, report, kit);
    let memory: Arc<dyn ryo_lint::MemoryPort> = Arc::new(ryo_lint::outbound::memory::factory::sysinfo(memory));
    Box::new(ryo_lint::inbound::use_cases::rows::use_case::RowsUseCaseImpl::new(
        ryo_lint::inbound::use_cases::rows::use_case::RowsPorts { lint, memory },
    ))
}
/// Findings 7 and 8, ledger L54 (proof): `query::run` maps a lint refusal through lint's one mapping, naming the rule only
/// among several queries (mirrors `fn among(error: RunError, plural: bool) -> RunError`
/// @2a207464c:crates/ryo/crates/sdk/src/resources/query/run/schemas.rs:39).
fn run(
    rows: &dyn RowsUseCase,
    request: ryo::query::RunRequest,
) -> Result<ryo::query::RunReport, ryo::query::RunError> {
    let plurality =
        if request.queries.len() > 1 { ryo_lint::QueryPlurality::Several } else { ryo_lint::QueryPlurality::One };
    rows.rows(request).map_err(|error| ryo::query::RunError::from_lint(error, plurality))
}
/// Finding 7: a repository over a one-byte budget is refused `TooLarge`, which the restated test matches by name.
fn too_large(answer: &Result<ryo::query::RunReport, ryo::query::RunError>) -> bool {
    matches!(answer, Err(ryo::query::RunError::TooLarge { .. }))
}

/// Finding 2 and REQ-SDK-6: what Tastemaker keeps in a `OnceLock` across threads.
fn shared<T: Send + Sync>() {}
/// Finding 2: the composed linter is `Send + Sync` and `'static` behind its one box.
fn linter_is_shared() {
    shared::<ryo::linter::Linter>();
    shared::<ryo::linter::WorkerPool>();
    shared::<Box<dyn LintUseCase>>();
}

/// Ledger L79 (proof): the cache makes the running build's identity, or answers why it cannot.
fn b() -> Result<ryo_cache::BuildIdentity, ryo_cache::CacheError> {
    ryo_cache::outbound::cache::factory::running_build()
}
/// Ledger L79: the three stores a caller picks, through the SDK alone; `at` answers a `Result` before `Linter::new`.
fn stores(
    languages: ryo::linter::Languages,
    pool: ryo::linter::WorkerPool,
    directory: PathBuf,
) -> Result<ryo::linter::Linter, ryo::linter::CacheError> {
    let _one_call = ryo::linter::cache::off();
    let _again = ryo::linter::cache::memory();
    Ok(ryo::linter::Linter::new(languages, pool, ryo::linter::cache::at(directory)?))
}
/// Ledger L49 (proof) and owner D6: the metered images keep a clone of the line report and the kit and pass both.
fn metered(
    languages: ryo::linter::Languages,
    pool: ryo::linter::WorkerPool,
) -> (ryo::linter::Linter, ryo_lint::outbound::session_report::adapters::check_session_line::adapter::CheckSessionLineAdapter) {
    let report = ryo::linter::report::check_session_line();
    let kept = report.clone();
    let _event = ryo::linter::report::node_counters_event();
    let _off = ryo::linter::report::off();
    (ryo::linter::Linter::instrumented(languages, pool, ryo::linter::cache::off(), ryo::linter::InstrumentsOff::new(), report), kept)
}
/// Ledger L53 (proof): a language's fixed-name refusal prints, named through the SDK.
fn e(x: &ryo::linter::FixedNamesError) -> String {
    x.to_string()
}
/// Ledger L56 (proof) and finding 6: what the SDK's callers build their requests with and match their reports by.
type V<'a> = ryo::query::QueryView<'a>;
/// Finding 6: the module catalog's sources and an observation's scope, through the SDK alone (mirrors
/// `ryo::query::RyoQlQuery::with_modules(` @2a207464c:crates/ryo/crates/executor/benches/lint_image/main.rs:88).
fn written(root: V<'_>, place: V<'_>, catalog: &ryo::query::QueryModuleCatalog) -> Option<ryo::query::StepScope> {
    let _query = ryo::query::RyoQlQuery::with_modules(root, place, catalog).ok()?;
    let _source = ryo::query::QueryModuleSource::try_new(root, place).ok()?;
    Some(ryo::query::StepScope::PerFile)
}
/// Finding 6: Tastemaker matches a refused rule by its kind; a finding's span and a host row's width read the table's names.
fn read_back(error: &ryo::query::RefusedQuery, glob: &ryo::linter::GlobRefusal) -> (ryo::query::RefusedKind, ryo::linter::ByteSpan, usize) {
    let _message: &ryo::query::RefusalMessage = &error.message;
    let _operator: Option<ryo::query::OperatorName> = None;
    let width: ryo::linter::Count = ryo::linter::Count(glob.0.len());
    (error.kind, error.span, width.0)
}
/// Ledger L24 (proof): each rule's own load-time plan, and the host relations it names.
fn r(p: &ryo_programs::Programs, o: ryo_operators::RuleOrdinal) -> usize {
    p.plan(o).demands().len() + p.hosted(o).len()
}
/// Ledger L39 (proof): the worker count is `Copy`, handed to the spread use case and the cross-file spread alike.
fn s(c: ryo_scheduler::WorkerCount) -> ryo_scheduler::WorkerCount {
    c
}
/// Ledger L45 with L88 (proof): the kept-run port's one read answers a `Result`.
fn l<K: KeptRunPort>(k: &K, i: &ScopeInputs) -> Result<KeptLookup, ryo_cache::CacheError> {
    k.lookup(i)
}
/// Ledger L66 (proof): the preparation holds only the kit.
fn p() -> Prep<ryo::linter::InstrumentsOff> {
    ryo_operators::prepare::service::PrepareService::new(ryo_measure::instruments::service::InstrumentsOff::new())
}
/// Ledger L76 (proof): lowering takes each worker rule with its given bases; a refusal is cloned.
fn w(rules: &[ryo_plan::WorkerRule]) -> usize {
    rules.len()
}
/// Ledger L76 (proof).
fn c(error: &ryo_ryoql::CheckError) -> ryo_ryoql::CheckError {
    error.clone()
}
/// A callback the catalog's list macro hands the catalog to.
macro_rules! take_catalog {
    ($($tokens:tt)*) => {};
}
/// Ledger L19 (proof): `each_relation!` expands from this crate.
mod relation_names {
    ryo_relations::each_relation!(take_catalog);
    take_catalog! { syntax { SyntaxChild syntax_child ; } }
}
/// The walk's skip of a store beneath and outside the root, for the restated `store_skip` cases (tests.tsv rows 58-65).
fn skips(store: &CallersStore, root: &ryo_language::RootPath) -> BTreeSet<Box<str>> {
    store.skipped(root).0.into_iter().collect()
}
