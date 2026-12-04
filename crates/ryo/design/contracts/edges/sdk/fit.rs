// Compile probes of edges/sdk: its listed interface used the way the moved code uses it, and its composition (sheet 5r)
// written over the listings of the crates it composes, with the SDK's own marker names, each generic over the kit.
use ryo_corpus::outbound::corpus::interface::CorpusPort;
use std::marker::PhantomData;
use std::path::{Component, Path, PathBuf};
use std::sync::Arc;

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
/// M3.49, sdk/src/resources/linter/lint/composition.rs:17 (2a207464c).
type Ops<K> = ryo_operators::operator_catalog::service::OperatorCatalogService<K>;
/// The comparisons over the kit.
/// M3.49, sdk/src/resources/linter/lint/composition.rs:17 (2a207464c).
type Cmp<K> = ryo_operators::compare::service::CompareService<K>;
/// The kernel set, holding the comparisons it binds tests through (ledger L66).
/// M3.49, sdk/src/resources/linter/lint/composition.rs:17 (2a207464c).
type Kn<K> = ryo_operators::kernels::service::KernelsService<Cmp<K>, K>;
/// The node-graph preparation, holding kernels and kit (M1.74).
/// M3.49, sdk/src/resources/linter/lint/composition.rs:17 (2a207464c).
type Prep<K> = ryo_operators::prepare::service::PrepareService<Kn<K>, K>;
/// The operators' run over the kernel set and the stops.
/// M3.49, sdk/src/resources/linter/lint/composition.rs:17 (2a207464c).
type RunS<K> = ryo_operators::run::service::RunService<Kn<K>, ryo_operators::stops::service::StopsService<K>, K>;
/// The store's column pool.
/// M3.49, sdk/src/resources/linter/lint/composition.rs:17 (2a207464c).
type Pool = ryo_store::ColumnPoolService;
/// The store factory handed to the scan, the population and the cross-file run.
/// M3.49, sdk/src/resources/linter/lint/composition.rs:17 (2a207464c).
type Stores<K> = ryo_store::Stores<Pool, K>;
/// The screen's two passes.
/// M3.49, sdk/src/resources/linter/lint/composition.rs:17 (2a207464c).
type Screen<K> = ryo_screen::inbound::use_cases::screen::use_case::ScreenUseCaseImpl<
    ryo_screen::domain::clauses::service::ClausesService<K>,
    ryo_screen::domain::witness_run::service::WitnessRunService<K>,
    K,
>;
/// The screens' preparation over the price and the comparisons its globs are bound through (ledger L47).
/// M3.49, sdk/src/resources/linter/lint/composition.rs:17 (2a207464c).
struct SdkPrepare<K>(PhantomData<fn() -> K>);
impl<K: Instruments> ryo_screen::inbound::use_cases::prepare_screens::use_case::PrepareScreensEnv for SdkPrepare<K> {
    type Price = ryo_screen::domain::price::service::PriceService<K>;
    type Compare = Cmp<K>;
    type Catalog = ryo_relations::CatalogService;
    type Description = ryo_relations::DescriptionService;
    type Instruments = K;
}
type Prices<K> = ryo_screen::inbound::use_cases::prepare_screens::use_case::PrepareScreensUseCaseImpl<SdkPrepare<K>>;

/// Finding 4, ledger L29: the parser's environment holds only the kit (the parser reads no operator word; mirrors
/// 2a207464c:crates/ryo/crates/query_language/src/outbound/syntax/adapters/winnow/adapter.rs:79).
struct SdkSyntax<K>(PhantomData<fn() -> K>);
impl<K: Instruments> ryo_ryoql::syntax::service::SyntaxEnv for SdkSyntax<K> {
    type Instruments = K;
}
/// Finding 4: lowering's environment including description, terms and partition (M3.49).
/// M3.49, sdk/src/resources/linter/lint/composition.rs:17 (2a207464c).
struct SdkLower<K>(PhantomData<fn() -> K>);
impl<K: Instruments> ryo_plan::lower::service::LowerEnv for SdkLower<K> {
    type Compare = Cmp<K>;
    type Description = ryo_relations::DescriptionService;
    type Terms = ryo_relations::TermsService;
    type Catalog = ryo_relations::CatalogService;
    type Operators = Ops<K>;
    type Passes = ryo_plan::passes::service::PassesService<K>;
    type Partition = ryo_plan::partition::service::PartitionService<K>;
    type Instruments = K;
}
/// Finding 4, ledger L24: the load's environment carries the preparation of each rule's own load-time plan (mirrors
/// Program::prepare at 2a207464c:crates/ryo/crates/executor/src/check_session/replay/batch.rs:233).
struct SdkLoad<K>(PhantomData<fn() -> K>);
impl<K: Instruments> ryo_programs::load::service::LoadEnv for SdkLoad<K> {
    type Terms = ryo_relations::TermsService;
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
/// M3.49, sdk/src/resources/linter/lint/composition.rs:17 (2a207464c).
struct SdkBind<K>(PhantomData<fn() -> K>);
impl<K: Instruments> ryo_programs::bind::service::BindEnv for SdkBind<K> {
    type Lower = ryo_plan::lower::service::LowerService<SdkLower<K>>;
    type Prepare = Prep<K>;
    type Instruments = K;
}
/// Finding 4: the scan's environment includes catalog, terms, screening and the shared preparation services.
/// M3.49, sdk/src/resources/linter/lint/composition.rs:17 (2a207464c).
struct SdkScan<K>(PhantomData<fn() -> K>);
impl<K: Instruments> ryo_execute::inbound::use_cases::scan::use_case::ScanEnv for SdkScan<K> {
    type Stores = Stores<K>;
    type Terms = ryo_relations::TermsService;
    type Catalog = ryo_relations::CatalogService;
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
/// M3.49, sdk/src/resources/linter/lint/composition.rs:17 (2a207464c).
struct SdkLint<K, B, D, G>(PhantomData<fn() -> (K, B, D, G)>);
impl<K: Instruments, B: RuleBudget + 'static, D: CorpusPort + 'static, G: CorpusPort + 'static> LintEnv
    for SdkLint<K, B, D, G>
{
    type DiskCorpus = D;
    type GivenCorpus = G;
    type Scan = ryo_execute::inbound::use_cases::scan::use_case::ScanUseCaseImpl<SdkScan<K>>;
    type Receive = ryo_cross_file::inbound::use_cases::receive::use_case::ReceiveUseCaseImpl<K>;
    type CrossFile = ryo_cross_file::inbound::use_cases::cross_file::use_case::CrossFileUseCaseImpl<SdkCrossFile<K, B>>;
    type Spread = ryo_scheduler::inbound::use_cases::spread::use_case::SpreadUseCaseImpl<K>;
    type Instruments = K;
}

/// Finding 17. Exercise the sibling module paths used by sdk/src/resources/linter/lint/types.rs:148-156.
mod domain {
    pub(crate) mod wiring {
        pub(crate) mod types {
            use super::super::super::*;
            /// The SDK's two points (finding 3), private, named as build 139's `lint` and composition were.
            #[derive(Clone, Copy)]
            pub(crate) enum SdkPoint {
                /// Around the composition in `Linter::new` and `Linter::instrumented`.
                LinterNew,
                /// Around one `Linter::lint` call.
                LinterLint,
            }
            impl From<SdkPoint> for PointName {
                fn from(point: SdkPoint) -> Self {
                    match point {
                        SdkPoint::LinterNew => PointName::from("sdk.linter.new"),
                        SdkPoint::LinterLint => PointName::from("sdk.linter.lint"),
                    }
                }
            }

            /// Finding 3, ledger L49: the one field of `Linter` is `Box<dyn LintUseCase>` over this, which reaches the kit without a
            /// generic `Linter`; an empty round answers before any work (mirrors `if requests.is_empty() { return Vec::new(); }`
            /// @2a207464c:crates/ryo/crates/sdk/src/resources/linter/lint/entry.rs:32).
            pub(crate) struct Measured<U, K> {
                /// The composed lint use case.
                pub(crate) inner: U,
                /// The kit the point is entered on.
                pub(crate) kit: K,
            }
            impl<U: LintUseCase, K: Instruments> LintUseCase for Measured<U, K> {
                fn lint(
                    &self,
                    requests: Vec<ryo::linter::LintRequest>,
                ) -> Vec<Result<ryo::linter::LintReport, ryo::linter::LintError>> {
                    if requests.is_empty() {
                        return Vec::new();
                    }
                    let asked = RowsIn::from(u64::try_from(requests.len()).unwrap_or(u64::MAX));
                    let start = self.kit.enter(SdkPoint::LinterLint.into());
                    let answers = self.inner.lint(requests);
                    self.kit.leave(
                        start,
                        asked,
                        RowsOut::from(u64::try_from(answers.len()).unwrap_or(u64::MAX)),
                    );
                    answers
                }
            }
        }
    }
}
use domain::wiring::types::{Measured, SdkPoint};

/// Finding 17. The entry constructs and dispatches through the field visible inside lint.
/// finding 17, sdk/src/resources/linter/lint/types.rs:148-156 (2a207464c).
mod resources {
    mod lint {
        mod types {
            pub(super) struct Handle(pub(super) Box<dyn super::super::super::LintUseCase>);
        }
        mod entry {
            use super::super::super::{Instruments, LintUseCase, domain::wiring::types::Measured};
            pub(super) fn dispatch<U: LintUseCase + 'static, K: Instruments>(
                inner: U,
                kit: K,
                requests: Vec<ryo::linter::LintRequest>,
            ) -> Vec<Result<ryo::linter::LintReport, ryo::linter::LintError>> {
                let handle = super::types::Handle(Box::new(Measured { inner, kit }));
                handle.0.lint(requests)
            }
        }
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
/// M3.23, sdk/src/resources/linter/lint/walk.rs:64-113 (2a207464c).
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
/// M3.23, sdk/src/resources/linter/lint/walk.rs:64-113 (2a207464c).
struct AtStore<P> {
    /// Lint's cached kept-run port over the cache's `file`.
    port: P,
    /// Where the store keeps, as the caller named it.
    directory: PathBuf,
}
impl<P: KeptRunPort> KeptRunPort for AtStore<P> {
    fn lookup(&self) -> Result<Box<dyn ryo_lint::KeptCall + '_>, ryo_cache::CacheError> {
        self.port.lookup()
    }
    /// M3.46: spell out the default only for generated traits lacking default bodies.
    fn keep(&self, call: Box<dyn ryo_lint::KeptCall + '_>, round: KeptRound) {
        call.publish(round);
    }
}
impl<P: KeptRunPort> KeptRun for AtStore<P> {
    fn closed_workers(&self, _workers: ryo_scheduler::WorkerCount) -> ryo_scheduler::WorkerCount {
        1_u32.into()
    }
    fn skipped(&self, root: &ryo_language::RootPath) -> ryo_corpus::SkippedDirectories {
        ryo_corpus::SkippedDirectories(store_skip(&self.directory, Path::new(&*root.0)).into_iter().collect())
    }
}
/// M3.23, findings 2, 10, 12, 14. Preserve the native location and identity result (stored.rs:445-457).
fn at<K: Instruments>(
    directory: PathBuf,
    kit: K,
    identity: impl FnOnce() -> Result<ryo_cache::BuildIdentity, ryo_cache::CacheError>,
) -> AtStore<impl KeptRunPort> {
    let location = ryo_cache::CacheLocation {
        directory: ryo_cache::CacheDirectory(directory.clone()),
        build: identity(),
    };
    let file = ryo_cache::outbound::cache::factory::file(location, kit);
    AtStore {
        port: ryo_lint::outbound::kept_run::factory::cached(file),
        directory,
    }
}
/// Owner D4, ledger L45: `cache::memory()` reuses within the process; nothing to skip.
/// M3.23, sdk/src/resources/linter/lint/walk.rs:64-113 (2a207464c).
struct MemoryStore<P> {
    /// Lint's cached kept-run port over the cache's `memory`.
    port: P,
}
impl<P: KeptRunPort> KeptRunPort for MemoryStore<P> {
    fn lookup(&self) -> Result<Box<dyn ryo_lint::KeptCall + '_>, ryo_cache::CacheError> {
        self.port.lookup()
    }
    /// M3.46: spell out the default only for generated traits lacking default bodies.
    fn keep(&self, call: Box<dyn ryo_lint::KeptCall + '_>, round: KeptRound) {
        call.publish(round);
    }
}
impl<P: KeptRunPort> KeptRun for MemoryStore<P> {
    fn closed_workers(&self, workers: ryo_scheduler::WorkerCount) -> ryo_scheduler::WorkerCount {
        workers
    }
    fn skipped(&self, _root: &ryo_language::RootPath) -> ryo_corpus::SkippedDirectories {
        ryo_corpus::SkippedDirectories(Vec::new())
    }
}
/// Owner D4, ledger L45: the in-process store.
/// M3.23, sdk/src/resources/linter/lint/walk.rs:64-113 (2a207464c).
fn memory() -> MemoryStore<impl KeptRunPort> {
    let store = ryo_cache::outbound::cache::factory::memory(ryo_measure::instruments::service::InstrumentsOff::new());
    MemoryStore {
        port: ryo_lint::outbound::kept_run::factory::cached(store),
    }
}
/// Ledger L87 (requests/validate.md V2): every validate refusal is `LintError::Rule`, as build 139 (mirrors
/// `Ok(_) | Err(ValidateError::Catalog { .. }) => Unrunnable { id, reason }`, `Err(error) => LintError::Rule { id, error }`
/// @2a207464c:crates/ryo/crates/sdk/src/resources/linter/lint/session/entry.rs:200-203); an `UnknownKind` is spanned as
/// build 139's SDK printed it (query/validate/schemas.rs:229-260).
struct SdkRefusal<V> {
    /// The validate use case receiving only admission refusals.
    validate: V,
    /// The language declarations supplied to the typed checker.
    named: Vec<ryo_ryoql::NamedRelationSchema>,
}
impl<V: ValidateUseCase> ryo_lint::RefusalPort for SdkRefusal<V> {
    fn refusal(&self, query: ryo_ryoql::RyoQlQuery, hosted: &[ryo_relations::HostedRelation]) -> ryo_lint::Refusal {
        let whole = ryo_ryoql::QuerySpan {
            start: ryo_ryoql::ByteOffset::from(0),
            end: ryo_ryoql::ByteOffset::from(<&str>::from(query.root()).len()),
        };
        let request = ryo::query::ValidateRequest {
            observations: Vec::new(),
            text: query,
            hosted: hosted.to_vec(),
            named: self.named.clone(),
        };
        match self.validate.validate(request) {
            Err(ryo::query::ValidateError::Refused { error }) => ryo_lint::Refusal::Spanned(error),
            Err(ryo::query::ValidateError::Uncompilable { error }) => {
                let rendered = error.to_string();
                let diagnostic = match error.origin {
                    ryo_ryoql::Attribution::Located(origin)
                        if <&str>::from(origin.source_id.text()) != "<query>" || !origin.trace.sites().is_empty() =>
                    {
                        let invalid = ryo_ryoql::CheckError::Invalid { span: error.span, message: error.message };
                        ryo_ryoql::CheckError::Located { origin, error: Box::new(invalid) }
                    }
                    _ => ryo_ryoql::CheckError::Invalid { span: whole, message: rendered.into() },
                };
                ryo_lint::Refusal::Spanned(diagnostic.into())
            }
            Err(ryo::query::ValidateError::UnknownKind { reason, origin }) => {
                let invalid = |span| ryo_ryoql::CheckError::Invalid {
                    span,
                    message: reason.clone(),
                };
                // located only outside the root text (a module, or a trace), as schemas.rs:248-262; else the whole text
                let root = ryo_ryoql::QuerySourceId::from(ryo::query::QueryView::from("<query>"));
                let error = match origin {
                    ryo::query::Attribution::Located(origin)
                        if origin.source_id != root || !origin.trace.sites().is_empty() =>
                    {
                        ryo_ryoql::CheckError::Located {
                            error: Box::new(invalid(origin.span)),
                            origin,
                        }
                    }
                    ryo::query::Attribution::Located(_) | ryo::query::Attribution::Unlocated => invalid(whole),
                };
                ryo_lint::Refusal::Spanned(ryo::query::RefusedQuery::from(error))
            }
            Ok(_) => ryo_lint::Refusal::Unspanned,
        }
    }
}

/// Finding 4: M3.49: compose lowering over its injected services (executor/src/check_session/replay/batch.rs:233).
fn lower_service<K: Instruments>(kit: &K) -> ryo_plan::lower::service::LowerService<SdkLower<K>> {
    ryo_plan::lower::service::LowerService::new(
        Cmp::new(kit.clone()),
        Default::default(),
        Default::default(),
        Default::default(),
        Ops::new(kit.clone()),
        ryo_plan::passes::service::PassesService::new(kit.clone()),
        ryo_plan::partition::service::PartitionService::new(kit.clone()),
        kit.clone(),
    )
}
/// Ledger L66: the run over the kernel set that holds the comparisons.
/// M3.49, sdk/src/resources/linter/lint/composition.rs:17 (2a207464c).
fn run_service<K: Instruments>(kit: &K) -> RunS<K> {
    RunS::new(
        Kn::new(Cmp::new(kit.clone()), kit.clone()),
        ryo_operators::stops::service::StopsService::new(kit.clone()),
        kit.clone(),
    )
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
) -> LintPorts<SdkLint<K, B, impl CorpusPort, impl CorpusPort>> {
    let named = schemas(&languages);
    let scope_languages = languages
        .0
        .iter()
        .map(|c| ryo_lint::ScopeLanguage {
            name: c.name().clone(),
            build: c.build().clone(),
        })
        .collect();
    let closed_workers = kept.closed_workers(workers);
    let skips: Vec<Box<str>> = languages
        .skipped()
        .into_keys()
        .map(|directory| Box::<str>::from(<&str>::from(directory)))
        .collect();
    let port: Arc<dyn ryo_language::LanguagePort> = Arc::new(ryo_language::outbound::language::factory::linked(
        languages,
        kit.clone(),
    ));
    let stores = Stores::<K>::new(Pool::new(), kit.clone());
    let syntax = ryo_ryoql::syntax::service::SyntaxService::<SdkSyntax<K>>::new(kit.clone());
    let load = ryo_programs::load::service::LoadService::<SdkLoad<K>>::new(
        ryo_ryoql::parse::service::ParseService::new(syntax, kit.clone()),
        lower_service(&kit),
        Prep::new(Kn::new(Cmp::new(kit.clone()), kit.clone()), kit.clone()),
        Default::default(),
        kit.clone(),
    );
    let bind = ryo_programs::bind::service::BindService::<SdkBind<K>>::new(
        lower_service(&kit),
        Prep::new(Kn::new(Cmp::new(kit.clone()), kit.clone()), kit.clone()),
        kit.clone(),
    );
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
        Prices::new(
            ryo_screen::domain::price::service::PriceService::new(kit.clone()),
            Cmp::new(kit.clone()),
            Default::default(),
            Default::default(),
            kit.clone(),
        ),
        ryo_tree::LocateService::new(kit.clone()),
        Default::default(),
        Default::default(),
        kit.clone(),
    );
    let population =
        ryo_cross_file::inbound::use_cases::project_population::use_case::ProjectPopulationUseCaseImpl::new(
            Arc::clone(&port),
            stores.clone(),
            kit.clone(),
        );
    let cross_file =
        ryo_cross_file::inbound::use_cases::cross_file::use_case::CrossFileUseCaseImpl::<SdkCrossFile<K, B>>::new(
            Arc::clone(&port),
            stores,
            run_service(&kit),
            ryo_tree::LocateService::new(kit.clone()),
            ryo_cross_file::domain::spread::service::SpreadService::new(
                Arc::clone(&scheduler),
                closed_workers,
                kit.clone(),
            ),
            budget,
            kit.clone(),
        );
    let kept = Arc::new(kept);
    let walked = Arc::clone(&kept);
    let disk_kit = kit.clone();
    let given_kit = kit.clone();
    LintPorts {
        scope_languages,
        languages: Arc::clone(&port),
        load: Arc::new(ryo_lint::outbound::load::factory::programs(load)),
        population: Arc::new(population),
        scan,
        receive: ryo_cross_file::inbound::use_cases::receive::use_case::ReceiveUseCaseImpl::new(kit.clone()),
        cross_file,
        disk_corpus: Box::new(
            move |root: &ryo_language::RootPath, given: Vec<ryo_corpus::CorpusFile>| {
                let mut skipped = ryo_corpus::SkippedDirectories(skips.clone());
                skipped.0.extend(walked.skipped(root).0);
                ryo_corpus::outbound::corpus::factory::ignore(
                    ryo_language::RootPath(root.0.clone()),
                    given,
                    skipped,
                    disk_kit.clone(),
                )
            },
        ),
        given_corpus: Box::new(move |given, inventory| {
            ryo_corpus::outbound::corpus::factory::memory(given, inventory, given_kit.clone())
        }),
        globs: Arc::new(ryo_lint::outbound::path_globs::factory::globset()),
        kept_run: kept,
        session_report: report,
        refusal: Arc::new(SdkRefusal {
            validate: compose_validate(port, kit.clone()),
            named,
        }),
        spread: ryo_scheduler::inbound::use_cases::spread::use_case::SpreadUseCaseImpl::new(
            Arc::clone(&scheduler),
            workers,
            kit.clone(),
        ),
        scheduler,
        workers,
        instruments: kit,
    }
}

/// Findings 2 and 3, ledger L1 and L49: `Linter::instrumented`'s composition boxes the use case over the caller's kit,
/// which `Instruments` makes `'static`, entering `sdk.linter.new` around it.
/// M3.49, sdk/src/resources/linter/lint/composition.rs:17 (2a207464c).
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
    let ports = compose(
        languages,
        scheduler,
        workers,
        kept,
        budget,
        Arc::new(report),
        kit.clone(),
    );
    let inner = LintUseCaseImpl::new(ports);
    kit.leave(start, RowsIn::from(0), RowsOut::from(0));
    Box::new(Measured { inner, kit })
}
/// Owner D4, D6: `Linter::new` is `instrumented` with `InstrumentsOff` and `report::off()`.
/// M3.49, sdk/src/resources/linter/lint/composition.rs:17 (2a207464c).
fn new<C: KeptRun + 'static>(
    languages: ryo_language::Languages,
    scheduler: Arc<dyn ryo_scheduler::SchedulerPort>,
    workers: ryo_scheduler::WorkerCount,
    kept: C,
) -> Box<dyn LintUseCase> {
    let report = ryo_lint::outbound::session_report::factory::off();
    instrumented(
        languages,
        scheduler,
        workers,
        kept,
        ryo::linter::InstrumentsOff::new(),
        report,
    )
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
    let headings = SdkHeadings {
        named: schemas(&languages),
        check: ryo_ryoql::CheckService::<SdkCheck<_>>::new(
            ryo_ryoql::SyntaxService::<SdkSyntax<_>>::new(kit.clone()),
            Default::default(),
            Ops::new(kit.clone()),
            kit.clone(),
        ),
        lower: lower_service(&kit),
    };
    let lint = Box::new(move |bytes| {
        let guard = ryo_lint::outbound::budget::factory::resident_memory(
            ryo_lint::outbound::memory::factory::sysinfo(memory),
            bytes,
        );
        compose(
            languages.clone(),
            scheduler.clone(),
            workers,
            ryo::linter::cache::off(),
            guard,
            Arc::new(ryo_lint::outbound::session_report::factory::off()),
            kit.clone(),
        )
    });
    Box::new(ryo_lint::inbound::use_cases::rows::use_case::RowsUseCaseImpl::new(
        ryo_lint::inbound::use_cases::rows::use_case::RowsPorts {
            headings: Arc::new(headings),
            lint,
            memory: Arc::new(ryo_lint::outbound::memory::factory::sysinfo(memory)),
        },
    ))
}
/// Finding 6, M3.9/M3.14. Lint attaches the ordinal once (sdk/src/resources/query/run/schemas.rs:39-65).
fn run(rows: &dyn RowsUseCase, request: ryo::query::RunRequest) -> Result<ryo::query::RunReport, ryo::query::RunError> {
    rows.rows(request)
}
/// Finding 4. Run a repository exceeding one byte through the public entry (main lint/entry_test.rs:295-302).
fn too_large(languages: ryo::linter::Languages, pool: &ryo::linter::WorkerPool, request: ryo::query::RunRequest) {
    let answer = ryo::query::run(
        languages,
        pool,
        ryo::linter::MemoryBudget::Bytes(std::num::NonZeroU64::MIN),
        request,
    );
    assert!(matches!(answer, Err(ryo::query::RunError::TooLarge { .. })));
}

/// Finding 2 and REQ-SDK-6: what Tastemaker keeps in a `OnceLock` across threads.
/// M3.23, sdk/src/resources/linter/lint/composition.rs:17 (2a207464c).
fn shared<T: Send + Sync>() {}
/// Finding 2: the composed linter is `Send + Sync` and `'static` behind its one box.
/// M3.23, sdk/src/resources/linter/lint/composition.rs:17 (2a207464c).
fn linter_is_shared() {
    shared::<ryo::linter::Linter>();
    shared::<ryo::linter::WorkerPool>();
    shared::<Box<dyn LintUseCase>>();
}

/// Ledger L79 (proof): the cache makes the running build's identity, or answers why it cannot.
/// M3.23, sdk/src/resources/linter/lint/composition.rs:17 (2a207464c).
fn b() -> Result<ryo_cache::BuildIdentity, ryo_cache::CacheError> {
    ryo_cache::outbound::cache::factory::running_build()
}
/// M3.23: the caller passes the disk adapter directly; identity failure is delivered at lookup (stored.rs:445-457).
fn stores(languages: ryo::linter::Languages, pool: ryo::linter::WorkerPool, directory: PathBuf) -> ryo::linter::Linter {
    let _one_call = ryo::linter::cache::off();
    let _again = ryo::linter::cache::memory();
    ryo::linter::Linter::new(languages, pool, ryo::linter::cache::at(directory))
}
/// Ledger L49 (proof) and owner D6: the metered images keep a clone of the line report and the kit and pass both.
/// M3.23, sdk/src/resources/linter/lint/composition.rs:17 (2a207464c).
fn metered<K: Instruments>(
    languages: ryo::linter::Languages,
    pool: ryo::linter::WorkerPool,
    directory: PathBuf,
    kit: K,
) -> (
    ryo::linter::Linter,
    ryo_lint::outbound::session_report::adapters::check_session_line::adapter::CheckSessionLineAdapter,
) {
    let report = ryo::linter::report::check_session_line();
    let kept = report.clone();
    let _event = ryo::linter::report::node_counters_event();
    let _off = ryo::linter::report::off();
    (
        ryo::linter::Linter::instrumented(
            languages,
            pool,
            ryo::linter::cache::at_with(directory, kit.clone()),
            kit,
            report,
        ),
        kept,
    )
}
/// Ledger L53 (proof): a language's fixed-name refusal prints, named through the SDK.
/// M3.20, sdk/src/resources/query/validate/schemas.rs:211-221 (2a207464c).
fn e(x: &ryo::linter::FixedNamesError) -> String {
    x.to_string()
}
/// Ledger L56 (proof) and finding 6: what the SDK's callers build their requests with and match their reports by.
/// M3.20, sdk/src/resources/query/validate/schemas.rs:211-221 (2a207464c).
type V<'a> = ryo::query::QueryView<'a>;
/// Finding 6: the module catalog's sources and an observation's scope, through the SDK alone (mirrors
/// `ryo::query::RyoQlQuery::with_modules(` @2a207464c:crates/ryo/crates/executor/benches/lint_image/main.rs:88).
fn written(root: V<'_>, place: V<'_>, catalog: &ryo::query::QueryModuleCatalog) -> Option<ryo::query::StepScope> {
    let _query = ryo::query::RyoQlQuery::with_modules(root, place, catalog).ok()?;
    let _source = ryo::query::QueryModuleSource::try_new(root, place).ok()?;
    Some(ryo::query::StepScope::PerFile)
}
/// Finding 6: Tastemaker matches a refused rule by its kind; a finding's span and a host row's width read the table's names.
/// M3.20, sdk/src/resources/query/validate/schemas.rs:211-221 (2a207464c).
fn read_back(
    error: &ryo::query::RefusedQuery,
    glob: &ryo::linter::GlobRefusal,
) -> (ryo::query::RefusedKind, ryo::query::QuerySpan, usize) {
    let _message: &ryo::query::RefusalMessage = &error.message;
    let width: ryo::linter::Count = ryo::linter::Count::from(glob.0.len());
    (error.kind, error.span, usize::from(width))
}
/// Ledger L24 (proof): each rule's own load-time plan, and the host relations it names.
/// M1.74, executor/src/check_session/replay/batch.rs:233 (2a207464c).
fn r(p: &ryo_programs::Programs, o: ryo_operators::RuleOrdinal) -> usize {
    p.plan(o).demands().len() + p.hosted(o).len()
}
/// Ledger L39 (proof): the worker count is `Copy`, handed to the spread use case and the cross-file spread alike.
/// M1.74, executor/src/check_session/replay/batch.rs:233 (2a207464c).
fn s(c: ryo_scheduler::WorkerCount) -> [ryo_scheduler::WorkerCount; 2] {
    [c, c]
}
/// Ledger L45 with L88 (proof): the kept-run port's one read answers a `Result`.
/// M1.74, executor/src/check_session/replay/batch.rs:233 (2a207464c).
fn l<K: KeptRunPort>(k: &K, i: &ScopeInputs, round: KeptRound) -> Result<KeptLookup, ryo_cache::CacheError> {
    let call = k.lookup()?;
    let found = call.scope(i);
    k.keep(call, round);
    Ok(found)
}
/// M1.74: construct the kernel service and supply it to preparation (executor replay/batch.rs:233).
fn p() -> Prep<ryo::linter::InstrumentsOff> {
    let kit = ryo_measure::InstrumentsOff::new();
    Prep::new(Kn::new(Cmp::new(kit.clone()), kit.clone()), kit)
}
/// Ledger L76 (proof): lowering takes each worker rule with its given bases; a refusal is cloned.
/// M1.74, executor/src/check_session/replay/batch.rs:233 (2a207464c).
fn w(lower: &impl ryo_plan::Lower, plan: &ryo_plan::Plan, rules: &[ryo_plan::WorkerRule]) -> ryo_plan::StepNodes {
    lower.logical(plan, rules, |_, nodes| nodes)
}
/// Ledger L76 (proof).
/// M1.74, executor/src/check_session/replay/batch.rs:233 (2a207464c).
fn c(error: &ryo_ryoql::CheckError) -> ryo_ryoql::CheckError {
    error.clone()
}
/// A callback the catalog's list macro hands the catalog to.
macro_rules! take_catalog {
    ($($tokens:tt)*) => {};
}
/// Ledger L19 (proof): `each_relation!` expands from this crate.
/// M3.20, sdk/src/resources/query/run/schemas.rs:25-35 (2a207464c).
mod relation_names {
    ryo_relations::each_relation!(take_catalog);
    take_catalog! { syntax { SyntaxChild syntax_child ; } }
}
/// The walk's skip of a store beneath and outside the root, for the restated `store_skip` cases (tests.tsv rows 58-65).
/// M3.23, sdk/src/resources/linter/lint/walk.rs:64-113 (2a207464c).
fn skips() {
    let store = at(PathBuf::from("/project/cache"), ryo_measure::InstrumentsOff::new(), b);
    assert_eq!(
        store.skipped(&ryo_language::RootPath("/project".into())).0,
        vec![Box::from("./cache")]
    );
    assert!(store.skipped(&ryo_language::RootPath("/other".into())).0.is_empty());
}

/// Findings 1 and 6, named language input to both checkers (query/run/schemas.rs:25-35).
fn schemas(languages: &ryo_language::Languages) -> Vec<ryo_ryoql::NamedRelationSchema> {
    languages
        .0
        .iter()
        .flat_map(|c| c.walk().named_declarations())
        .map(|relation| ryo_ryoql::NamedRelationSchema {
            name: ryo_relations::RelationName(relation.name.to_string().into()),
            columns: relation
                .columns
                .iter()
                .map(|c| ryo_table::ShapeColumn {
                    name: ryo_table::ColumnName(c.name.to_string().into()),
                    kind: c.kind,
                })
                .collect(),
        })
        .collect()
}

/// M3.9, M3.53. The headings adapter checks the whole bundle (query/run/schemas.rs:16-35).
struct SdkHeadings<C, L> {
    /// Resolves names and modules before the walk.
    check: C,
    /// Judges the checked query to obtain projection order.
    lower: L,
    /// Supplies the registered named relations independently of kind vocabulary.
    named: Vec<ryo_ryoql::NamedRelationSchema>,
}
impl<C: ryo_ryoql::Check + Send + Sync, L: ryo_plan::Lower + Send + Sync> ryo_lint::QueryHeadingsPort
    for SdkHeadings<C, L>
{
    fn headings(&self, query: &ryo_ryoql::RyoQlQuery) -> Result<Vec<ryo_lint::Heading>, ryo_lint::Message> {
        let checked = self
            .check
            .check(ryo_ryoql::QueryRequest {
                text: query.clone(),
                hosted: Vec::new(),
                observations: Vec::new(),
                named: self.named.clone(),
            })
            .map_err(|e| ryo_lint::Message(ryo_ryoql::RefusedQuery::from(e).to_string().into()))?;
        let judged = self
            .lower
            .judge(&checked, &ryo_relations::KindVocabularies(Vec::new()))
            .map_err(|error| ryo_lint::Message(match error {
                ryo_plan::PlanError::Refused(check) => ryo_ryoql::RefusedQuery::from(check).to_string(),
                other => other.to_string(),
            }.into()))?;
        Ok(judged.headings.into_iter().map(|c| ryo_lint::Heading(c.0)).collect())
    }
}

/// M3.25, M3.26. Build a host span and read the canonical report operator at the SDK boundary.
/// M3.53, sdk/src/resources/query/run/schemas.rs:25-35 (2a207464c).
fn sdk_names(name: ryo::query::OperatorName) -> (ryo::linter::Cell, ryo::query::OperatorWord<'static>) {
    let span = ryo::linter::ByteSpan {
        start: ryo::linter::Offset::from(1_u32),
        end: 3_u32.into(),
    };
    (ryo::linter::Cell::Span(span), ryo::query::operator_word(name))
}

/// M3.24. The harness obtains its one configured pool (benchmark local/adapter.rs:80-86).
fn default_pool<K: Instruments>(kit: K) -> Result<ryo::linter::WorkerPool, ryo_scheduler::SchedulerError> {
    ryo::linter::WorkerPool::try_default(kit)
}

/// M1.2/6/8/10 and M2.99. Construct typed operands and carry pool width through numeric conversion.
/// M3.25, sdk/src/resources/query/run/schemas.rs:25-35 (2a207464c).
fn operands(raw: u32, offset: usize, point: PointName) {
    let _: ryo_measure::Unmeasured = ryo_measure::InstrumentsOff::new().enter(point);
    assert_eq!(u32::from(ryo_table::Half::from(raw)), raw);
    assert_eq!(u32::from(ryo_operators::PlanNodeId::from(raw)), raw);
    assert_eq!(usize::from(ryo_ryoql::ByteOffset::from(offset)), offset);
    assert_eq!(u32::from(ryo_scheduler::WorkerCount::from(raw)), raw);
}
/// M1.40/42/44. Retain the operator refusal, expose step calls and print the checked-id fault.
/// M3.25, sdk/src/resources/query/run/schemas.rs:25-35 (2a207464c).
fn admission(fault: ryo_operators::OperatorFault, steps: &ryo_plan::expansion::steps::value::Steps) {
    let _error = ryo_plan::PlanError::Admission(fault);
    let _: &[ryo_operators::OperatorCall] = steps.calls();
    let error: &dyn std::error::Error = &ryo_plan::RuleIdSchemaError::Blank;
    let _message = error.to_string();
}
/// M1.54–56/M3.21. Build the requested query, read the accepted summary and order observation names.
/// M3.25, sdk/src/resources/query/run/schemas.rs:25-35 (2a207464c).
fn query_evidence(
    check: &impl ryo_validate::CheckPort,
    checked: &ryo_ryoql::CheckedQuery,
    name: ryo_ryoql::ObservationName,
    text: &str,
) {
    let query = ryo_ryoql::RyoQlQuery::try_from(ryo_ryoql::QueryView::from(text));
    if let Ok(query) = query {
        assert_eq!(<&str>::from(query.root()), text);
    }
    let _: ryo_ryoql::QuerySummary = check.summary(checked);
    let _: std::collections::BTreeSet<_> = [name.clone(), name].into_iter().collect();
}
/// M2.102/104. Give a request its inventory and publish the updates belonging to this call.
/// M3.23, executor/src/check_session/replay/stored.rs:445-457 (2a207464c).
fn retained(
    cache: &impl ryo_cache::outbound::cache::interface::CachePort,
    updates: &ryo_cache::Kept,
    inventory: Arc<ryo_language::GivenProjectInventory>,
) -> Result<ryo_language::GivenProjectInventory, ryo_cache::CacheError> {
    cache.keep(updates)?;
    Ok(inventory.as_ref().clone())
}
/// M3.9/14/15/22/41. Read headings and exercise the public formatting contracts and row limit.
/// M3.23, executor/src/check_session/replay/stored.rs:445-457 (2a207464c).
fn query_ports<K: Instruments>(
    port: &impl ryo_lint::QueryHeadingsPort,
    query: &ryo_ryoql::RyoQlQuery,
    ports: &ryo_validate::inbound::use_cases::validate::use_case::ValidatePorts<K>,
    error: &ryo_validate::ValidateError,
    lint: &ryo_lint::LintError,
    memory: &ryo_lint::MemoryError,
) -> Result<Vec<ryo_lint::Heading>, ryo_lint::Message> {
    let _: [&dyn std::error::Error; 2] = [lint, memory];
    let _message = error.to_string();
    let _description = format!("{ports:?}");
    assert_eq!(usize::from(ryo_lint::RowLimit::from(20_usize)), 20);
    port.headings(query)
}
/// M3.26. Render the public operator word using the catalog that owns its spelling.
/// M3.23, executor/src/check_session/replay/stored.rs:445-457 (2a207464c).
fn catalog_word(name: ryo::query::OperatorName) -> ryo::query::OperatorWord<'static> {
    use ryo_operators::OperatorCatalog;
    Ops::new(ryo_measure::InstrumentsOff::new()).word(name)
}

/// M3.26. Read every accepted operator in order (sdk/src/resources/query/validate/entry.rs at 2a207464c).
fn report_words(report: &ryo::query::ValidateReport) -> Vec<ryo::query::OperatorWord<'static>> {
    report
        .operators
        .iter()
        .copied()
        .map(ryo::query::operator_word)
        .collect()
}

/// M2.81/82 and D6. The reporter retained at composition writes the session tally after the call.
/// The measured source is sdk/src/resources/linter/lint/session/entry.rs:334-336 (2a207464c).
fn report_round<K: Instruments>(
    languages: ryo::linter::Languages,
    pool: ryo::linter::WorkerPool,
    directory: PathBuf,
    kit: K,
    requests: Vec<ryo::linter::LintRequest>,
    output: &mut dyn std::io::Write,
) -> std::io::Result<()> {
    let (linter, report) = metered(languages, pool, directory, kit);
    let answers = linter.lint(requests);
    report.write(output)?;
    drop(answers);
    Ok(())
}

/// M3.12. Frame each registered language once in registration order (executor/check_session/replay/stored.rs:457).
fn scope_frame(inputs: &ScopeInputs, languages: &ryo::linter::Languages) {
    assert_eq!(inputs.languages.len(), languages.0.len());
    for (entry, connection) in inputs.languages.iter().zip(&languages.0) {
        assert_eq!((&entry.name, &entry.build), (connection.name(), connection.build()));
    }
}

/// A downstream caller supplies an independently named store with its own exclusion path.
/// M3.23/46, sdk/src/resources/linter/lint/walk.rs:31-36,64-113 (2a207464c).
struct CallersStore<C> {
    /// Supplies the caller's actual snapshot and the associated consuming publication.
    inner: C,
    /// Names the caller's files to exclude when they are beneath the walked root.
    directory: PathBuf,
}
impl<C: KeptRunPort> KeptRunPort for CallersStore<C> {
    fn lookup(&self) -> Result<Box<dyn ryo_lint::KeptCall + '_>, ryo_cache::CacheError> {
        self.inner.lookup()
    }
    fn keep(&self, call: Box<dyn ryo_lint::KeptCall + '_>, round: KeptRound) {
        self.inner.keep(call, round);
    }
}
impl<C: KeptRunPort> KeptRun for CallersStore<C> {
    fn skipped(&self, root: &ryo_language::RootPath) -> ryo_corpus::SkippedDirectories {
        ryo_corpus::SkippedDirectories(store_skip(&self.directory, Path::new(&*root.0)).into_iter().collect())
    }
    fn closed_workers(&self, workers: ryo_scheduler::WorkerCount) -> ryo_scheduler::WorkerCount {
        workers
    }
}
/// M3.23/46. The public Linter accepts the caller's store and uses it across a nonempty batch.
/// The caller supplies the disposition previously selected in sdk/src/resources/linter/lint/session/entry.rs:44-59.
fn caller_store<C: KeptRunPort + 'static>(
    inner: C,
    directory: PathBuf,
    languages: ryo::linter::Languages,
    pool: ryo::linter::WorkerPool,
    request: ryo::linter::LintRequest,
) -> Vec<Result<ryo::linter::LintReport, ryo::linter::LintError>> {
    let caller = CallersStore { inner, directory };
    ryo::linter::Linter::new(languages, pool, caller).lint(vec![request])
}

/// M3.12/47: pass both supplied overlays into the actual scope lookup (session/entry.rs:490-499,579-589).
fn overlay_lookup(
    call: &dyn ryo_lint::KeptCall, mut scope: ryo_lint::ScopeInputs, request: ryo_lint::LintRequest,
) -> ryo_lint::KeptLookup {
    scope.inputs.given_sources = match request.corpus {
        ryo_lint::Corpus::Given(sources) => sources.into(),
        ryo_lint::Corpus::Disk(_) => Arc::from([]),
    };
    scope.inputs.beside = request.beside.into();
    call.scope(&scope)
}

/// M3.52: one call borrows all missing program requests (session/entry.rs admission).
fn grouped_load<L: ryo_programs::Load + 'static>(
    service: L, groups: &[ryo_programs::LoadRequest<'_>],
) -> Vec<ryo_programs::LoadedRules> {
    use ryo_lint::LoadPort as _;
    let port = ryo_lint::outbound::load::factory::programs(service);
    port.load(ryo_lint::LoadGroups { groups })
}
