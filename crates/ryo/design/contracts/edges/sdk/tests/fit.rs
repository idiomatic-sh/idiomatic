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
use ryo_lint::{KeptRunPort, SessionReportPort};
use instrumentation::Instruments;
use instrumentation::{PointName, MeasurementCount};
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
type Pool<K> = ryo_store::ColumnPoolService<K>;
/// The store factory handed to the scan, the population and the cross-file run.
/// M3.49, sdk/src/resources/linter/lint/composition.rs:17 (2a207464c).
type Stores<K> = ryo_store::Stores<Pool<K>, K>;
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
    type Catalog = ryo_relations::CatalogService;
    type Lower = ryo_plan::lower::service::LowerService<SdkLower<K>>;
    type Prepare = Prep<K>;
    type Instruments = K;
}
/// Selects the concrete screen for each file (replay/batch.rs).
struct PassEnv<K>(PhantomData<K>);
impl<K: Instruments> ryo_execute::domain::screening_pass::service::ScreeningPassEnv for PassEnv<K> {
    type Screen = Screen<K>;
    type Instruments = K;
}
/// Uses the same store factory for population and execution (project.rs).
struct PopEnv<K, F>(PhantomData<fn() -> (K, F)>);
impl<K: Instruments, F: ryo_table::StoreFactory + Send>
    ryo_cross_file::inbound::use_cases::project_population::use_case::ProjectPopulationEnv for PopEnv<K, F>
{
    type Stores = F;
    type Catalog = ryo_relations::CatalogService;
    type Description = ryo_relations::DescriptionService;
    type Instruments = K;
}
/// Finding 4: the scan's environment includes catalog, terms, screening and the shared preparation services.
/// M3.49, sdk/src/resources/linter/lint/composition.rs:17 (2a207464c).
struct SdkScan<K, F>(PhantomData<fn() -> (K, F)>);
impl<K: Instruments, F: ryo_table::StoreFactory + Send> ryo_execute::inbound::use_cases::scan::use_case::ScanEnv for SdkScan<K, F> {
    type Openers = registration::Entries<Self>;
    type Stores = F;
    type Terms = ryo_relations::TermsService;
    type Catalog = ryo_relations::CatalogService;
    type ScreeningPass = ryo_execute::domain::screening_pass::service::ScreeningPassService<PassEnv<K>>;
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
struct SdkCrossFile<K, B, F>(PhantomData<fn() -> (K, B, F)>);
impl<K: Instruments, B: RuleBudget + 'static, F: ryo_table::StoreFactory + Send> ryo_cross_file::inbound::use_cases::cross_file::use_case::CrossFileEnv
    for SdkCrossFile<K, B, F>
{
    type Stores = F;
    type Run = RunS<K>;
    type Locate = ryo_tree::LocateService<K>;
    type Spread = ryo_cross_file::domain::spread::service::SpreadService<K>;
    type Budget = B;
    type Instruments = K;
}
/// Finding 4, ledger L51: lint's environment, the spread use case generic over the kit.
/// M3.49, sdk/src/resources/linter/lint/composition.rs:17 (2a207464c).
struct SdkLint<K, B, D, G, F>(PhantomData<fn() -> (K, B, D, G, F)>);
impl<K: Instruments, B: RuleBudget + 'static, D: CorpusPort + 'static, G: CorpusPort + 'static, F: ryo_table::StoreFactory + Send + 'static> LintEnv
    for SdkLint<K, B, D, G, F>
{
    type Compiled = ryo_lint::PathGlobs;
    type DiskCorpus = D;
    type GivenCorpus = G;
    type Scan = ryo_execute::inbound::use_cases::scan::use_case::ScanUseCaseImpl<SdkScan<K, F>>;
    type Receive = ryo_cross_file::inbound::use_cases::receive::use_case::ReceiveUseCaseImpl<K>;
    type CrossFile = ryo_cross_file::inbound::use_cases::cross_file::use_case::CrossFileUseCaseImpl<SdkCrossFile<K, B, F>>;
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
                    let asked = u64::try_from(requests.len()).unwrap_or(u64::MAX);
                    let start = self.kit.enter(SdkPoint::LinterLint.into());
                    let answers = self.inner.lint(requests);
                    self.kit.leave(
                        start,
                        &row_counts(asked.into(), u64::try_from(answers.len()).unwrap_or(u64::MAX).into()),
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
    pub(crate) mod lint {
        mod types {
            pub(super) struct Handle(pub(super) Box<dyn super::super::super::LintUseCase>);
        }
        pub(crate) mod entry {
            use super::super::super::{Instruments, LintUseCase, domain::wiring::types::Measured};
            pub(crate) fn dispatch<U: LintUseCase + 'static, K: Instruments>(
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

/// Enter the sibling resource through its entry and preserve each completed answer (lint/entry.rs:31-81).
fn sibling_dispatch<U: LintUseCase + 'static, K: Instruments>(inner: U, kit: K, req: ryo_lint::LintRequest) {
    let answers = resources::lint::entry::dispatch(inner, kit, vec![req]);
    assert_eq!(answers.len(), 1);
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
fn store_skip(store: &Path, root: &Path) -> Option<ryo_language::FilePath> {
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
    fn keep(&self, call: Box<dyn ryo_lint::KeptCall + '_>, changed: &mut dyn FnMut(&mut dyn FnMut(ryo_lint::ListedNumber, ryo_cache::KeptScope))) {
        self.port.keep(call, changed);
    }
}
impl<P: KeptRunPort> KeptRun for AtStore<P> {
    fn closed_workers(&self, _workers: ryo_scheduler::WorkerCount) -> ryo_scheduler::WorkerCount {
        1_u32.into()
    }
    fn skipped(&self, root: &ryo_language::RootPath) -> ryo_corpus::SkippedDirectories {
        ryo_corpus::SkippedDirectories(store_skip(&self.directory, Path::new(root.as_ref())).into_iter().collect())
    }
}
/// The production selector and its sibling cache fixture share a module-private identity seam.
pub mod cache_identity {
    use super::*;
    /// The production file store retains the identity result until lookup.
    mod composition {
        use super::*;
        /// M3.23, findings 2, 10, 12, 14. Preserve the native location and identity result (stored.rs:445-457).
        pub(super) fn at<K: Instruments>(
            directory: PathBuf,
            kit: K,
            identity: impl FnOnce() -> Result<ryo_cache::BuildIdentity, ryo_cache::CacheError>,
        ) -> AtStore<impl KeptRunPort> {
            let location = ryo_cache::CacheLocation {
                directory: ryo_cache::CacheDirectory(directory.clone()),
                build: identity(),
            };
            let file = ryo_cache::outbound::cache::factory::file(location, kit.clone());
            AtStore {
                port: ryo_lint::outbound::kept_run::factory::cached(file, kit),
                directory,
            }
        }
    }
    /// Only cache siblings can arrange a failed identity lookup.
    pub fn failed_identity(languages: ryo::linter::LanguageRegistrations, pool: ryo::linter::WorkerPool,
        directory: PathBuf, reason: ryo_cache::CacheFailure, requests: Vec<ryo::linter::LintRequest>) {
        let expected = ryo_cache::CacheError::Unidentified { reason: reason.clone() }.to_string();
        let store = composition::at(directory, LocalInstruments::default(),
            || Err(ryo_cache::CacheError::Unidentified { reason }));
        let linter = ryo::linter::Linter::new(languages, pool, store);
        assert!(linter.lint(Vec::new()).is_empty());
        assert_eq!(requests.len(), 2);
        let results = linter.lint(requests);
        assert_eq!(results.len(), 2);
        assert!(results.iter().all(|r| matches!(r, Err(ryo::linter::LintError::Execution { reason }) if reason.as_ref() == expected)));
    }
    /// Inspect the concrete store's native skip decisions through the production helper.
    pub(super) fn skips() {
        use composition::at;
    let store = at(PathBuf::from("/project/cache"), LocalInstruments::default(), b);
    assert_eq!(
        store.skipped(&ryo_language::RootPath::from("/project".to_owned())).0,
        vec![ryo_language::FilePath::from("./cache".to_string())]
    );
    assert!(store.skipped(&ryo_language::RootPath::from("/other".to_owned())).0.is_empty());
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
    fn keep(&self, call: Box<dyn ryo_lint::KeptCall + '_>, changed: &mut dyn FnMut(&mut dyn FnMut(ryo_lint::ListedNumber, ryo_cache::KeptScope))) {
        self.port.keep(call, changed);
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
    let store = ryo_cache::outbound::cache::factory::memory(LocalInstruments::default());
    MemoryStore {
        port: ryo_lint::outbound::kept_run::factory::cached(store, LocalInstruments::default()),
    }
}
/// Ledger L87 (requests/validate.md V2): every validate refusal is `LintError::Rule`, as build 139 (mirrors
/// `Ok(_) | Err(ValidateError::Catalog { .. }) => Unrunnable { id, reason }`, `Err(error) => LintError::Rule { id, error }`
/// @2a207464c:crates/ryo/crates/sdk/src/resources/linter/lint/session/entry.rs:200-203); an `UnknownKind` is spanned as
/// build 139's SDK printed it (query/validate/schemas.rs:229-260).
struct SdkRefusal<V>(V);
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
            named: Vec::new(),
        };
        match self.0.validate(request) {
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
            Err(ryo::query::ValidateError::UnknownKind { reason, origin, span }) => {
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
                            error: Box::new(invalid(span)),
                            origin,
                        }
                    }
                    ryo::query::Attribution::Located(_) | ryo::query::Attribution::Unlocated => invalid(span),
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
fn run_service<K: Instruments>(kit: &K, kernels: Kn<K>) -> RunS<K> {
    RunS::new(
        kernels,
        ryo_operators::stops::service::StopsService::new(kit.clone()),
        kit.clone(),
    )
}
/// Finding 4, ledger L29: `query::validate`'s composition and the refusal port's (mirrors
/// `match validate(linked, ValidateRequest { query, hosted, observations: Vec::new() })`
/// @2a207464c:crates/ryo/crates/sdk/src/resources/linter/lint/session/entry.rs:200).
fn compose_validate<K: Instruments, L: ryo_language::LanguagePort + 'static>(language: Arc<L>, kit: K) -> impl ValidateUseCase {
    let syntax = ryo_ryoql::syntax::service::SyntaxService::<SdkSyntax<K>>::new(kit.clone());
    let check = ryo_ryoql::check::service::CheckService::<SdkCheck<K>>::new(
        syntax,
        ryo_relations::CatalogService::default(),
        Ops::new(kit.clone()),
        kit.clone(),
    );
    ValidateUseCaseImpl::new(ValidatePorts {
        check: ryo_validate::outbound::check::factory::ryoql(check, kit.clone()),
        judge: ryo_validate::outbound::judge::factory::plan(lower_service(&kit), kit.clone()),
        language,
        instruments: kit,
    })
}

/// Findings 1, 4 and 5, ledgers L24, L39, L47, L51, L55, L66: `Linter::new`'s composition, every constructor as its
/// listing has it, generic over the kit and the cross-file budget (mirrors `build_engine(languages, pool, cache)`
/// @2a207464c:crates/ryo/crates/sdk/src/resources/linter/lint/composition.rs:17).
fn compose<K: Instruments, B: RuleBudget + 'static, C: KeptRun + 'static,
    F: ryo_table::StoreFactory + Clone + Send + 'static, D: CorpusPort + 'static>(
    languages: registration::RegisteredProviders<SdkScan<K, F>>,
    scheduler: Arc<dyn ryo_scheduler::SchedulerPort>,
    workers: ryo_scheduler::WorkerCount,
    kept: Arc<C>,
    budget: B,
    report: Arc<dyn SessionReportPort>,
    kit: K,
    stores: F,
    disk_corpus: Box<dyn Fn(&ryo_language::RootPath, Vec<ryo_corpus::CorpusFile>) -> D + Send + Sync>,
) -> LintPorts<SdkLint<K, B, D, impl CorpusPort, F>> {
    let registration::RegisteredProviders { metadata: languages, entries } = languages;
    let scope_languages = sdk_scope_languages(&languages);
    let closed_workers = kept.closed_workers(workers);
    let port = Arc::new(ryo_language::outbound::language::factory::linked(languages, kit.clone()));
    let syntax = ryo_ryoql::syntax::service::SyntaxService::<SdkSyntax<K>>::new(kit.clone());
    let kernels = Kn::new(Cmp::new(kit.clone()), kit.clone());
    let load = ryo_programs::load::service::LoadService::<SdkLoad<K>>::new(
        ryo_ryoql::parse::service::ParseService::new(syntax, kit.clone()),
        lower_service(&kit),
        Prep::new(kernels.clone(), kit.clone()),
        Default::default(),
        kit.clone(),
    );
    let bind = ryo_programs::bind::service::BindService::<SdkBind<K>>::new(
        lower_service(&kit),
        Prep::new(kernels.clone(), kit.clone()),
        ryo_relations::CatalogService::default(),
        kit.clone(),
    );
    let screen = Screen::new(
        ryo_screen::domain::clauses::service::ClausesService::new(kit.clone()),
        ryo_screen::domain::witness_run::service::WitnessRunService::new(kit.clone()),
        kit.clone(),
    );
    let scan = ryo_execute::inbound::use_cases::scan::use_case::ScanUseCaseImpl::<SdkScan<K, F>>::new(
        ryo_execute::domain::screening_pass::service::ScreeningPassService::<PassEnv<K>>::new(screen, kit.clone()),
        run_service(&kit, kernels.clone()),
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
        entries,
        kit.clone(),
    );
    let population =
        ryo_cross_file::inbound::use_cases::project_population::use_case::ProjectPopulationUseCaseImpl::<PopEnv<K, F>>::new(
            port.clone(),
            stores.clone(),
            ryo_relations::CatalogService::default(),
            ryo_relations::DescriptionService::default(),
            kit.clone(),
        );
    let cross_file =
        ryo_cross_file::inbound::use_cases::cross_file::use_case::CrossFileUseCaseImpl::<SdkCrossFile<K, B, F>>::new(
            port.clone(),
            stores,
            run_service(&kit, kernels),
            ryo_tree::LocateService::new(kit.clone()),
            ryo_cross_file::domain::spread::service::SpreadService::new(
                Arc::clone(&scheduler),
                closed_workers,
                kit.clone(),
            ),
            budget,
            kit.clone(),
        );
    let given_kit = kit.clone();
    LintPorts {
        scope_languages,
        languages: port.clone(),
        load: Arc::new(ryo_lint::outbound::load::factory::programs(load, kit.clone())),
        population: Arc::new(population),
        scan,
        receive: ryo_cross_file::inbound::use_cases::receive::use_case::ReceiveUseCaseImpl::new(kit.clone()),
        cross_file,
        disk_corpus,
        given_corpus: Box::new(move |given, inventory| {
            ryo_corpus::outbound::corpus::factory::memory(given, inventory, given_kit.clone())
        }),
        globs: Arc::new(ryo_lint::outbound::path_globs::factory::globset(kit.clone())),
        kept_run: kept,
        session_report: report,
        refusal: Arc::new(SdkRefusal(compose_validate(port, kit.clone()))),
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

/// Supply identical exclusions to the listing and execution walks (lint/walk.rs:31-36).
fn disk<K: Instruments>(root: &ryo_language::RootPath, given: Vec<ryo_corpus::CorpusFile>,
    skips: &[ryo_language::FilePath], kept: &dyn KeptRun, kit: K) -> impl CorpusPort + use<K> {
    let mut skipped = ryo_corpus::SkippedDirectories(skips.to_vec());
    skipped.0.extend(kept.skipped(root).0);
    ryo_corpus::outbound::corpus::factory::ignore(root.clone(), given, skipped, kit)
}
/// Collect the linked readers' exclusions before moving them into the language port (lint/walk.rs).
fn exclusions(languages: &ryo_language::Languages) -> Vec<ryo_language::FilePath> {
    languages.skipped().into_keys().map(|d| ryo_language::FilePath::from(<&str>::from(d).to_owned())).collect()
}
/// Findings 2 and 3, ledger L1 and L49: `Linter::instrumented`'s composition boxes the use case over the caller's kit,
/// which `Instruments` makes `'static`, entering `sdk.linter.new` around it.
/// M3.49, sdk/src/resources/linter/lint/composition.rs:17 (2a207464c).
fn instrumented<K: Instruments, C: KeptRun + 'static, R: SessionReportPort + 'static>(
    languages: registration::RegisteredProviders<SdkScan<K, Stores<K>>>,
    scheduler: Arc<dyn ryo_scheduler::SchedulerPort>,
    workers: ryo_scheduler::WorkerCount,
    kept: C,
    kit: K,
    report: R,
) -> Box<dyn LintUseCase> {
    let stores = Stores::new(Pool::new(kit.clone()), kit.clone());
    instrumented_with_stores(languages, scheduler, workers, kept, kit, report, stores)
}
/// Production and recording stores use identical wiring through the measured linter (lint/composition.rs:17).
fn instrumented_with_stores<F: ryo_table::StoreFactory + Clone + Send + 'static, K: Instruments, C: KeptRun + 'static, R: SessionReportPort + 'static>(
    languages: registration::RegisteredProviders<SdkScan<K, F>>,
    scheduler: Arc<dyn ryo_scheduler::SchedulerPort>,
    workers: ryo_scheduler::WorkerCount,
    kept: C,
    kit: K,
    report: R,
    stores: F,
) -> Box<dyn LintUseCase> {
    let start = kit.enter(SdkPoint::LinterNew.into());
    let budget = ryo_cross_file::domain::budget::service::UnboundedBudget::new(kit.clone());
    let skips = exclusions(&languages.metadata);
    let kept = Arc::new(kept);
    let walked = kept.clone();
    let disk_kit = kit.clone();
    let ports = compose(
        languages,
        scheduler,
        workers,
        kept,
        budget,
        Arc::new(report),
        kit.clone(),
        stores,
        Box::new(move |root, given| disk(root, given, &skips, walked.as_ref(), disk_kit.clone())),
    );
    let inner = LintUseCaseImpl::new(ports);
    kit.leave(start, &[]);
    Box::new(Measured { inner, kit })
}
/// Owner D4, D6: `Linter::new` composes through the instrumented path with the plain report.
/// M3.49, sdk/src/resources/linter/lint/composition.rs:17 (2a207464c).
fn new<C: KeptRun + 'static>(
    languages: registration::RegisteredProviders<SdkScan<LocalInstruments, Stores<LocalInstruments>>>,
    scheduler: Arc<dyn ryo_scheduler::SchedulerPort>,
    workers: ryo_scheduler::WorkerCount,
    kept: C,
) -> Box<dyn LintUseCase> {
    let report = ryo_lint::outbound::session_report::factory::off(LocalInstruments::default());
    instrumented(
        languages,
        scheduler,
        workers,
        kept,
        LocalInstruments::default(),
        report,
    )
}

/// Finding 5, ledger L55: `query::run` composes lint's resident-memory budget into the cross-file run and the same memory
/// port into the rows use case; one call, so it keeps nothing (owner D4) (mirrors
/// `sdk::lint::rows::answer(&linter, lint, .., memory)` @2a207464c:crates/ryo/crates/sdk/src/resources/query/run/entry.rs:70).
fn rows(
    languages: registration::RegisteredProviders<SdkScan<LocalInstruments, Stores<LocalInstruments>>>,
    scheduler: Arc<dyn ryo_scheduler::SchedulerPort>,
    workers: ryo_scheduler::WorkerCount,
    memory: ryo::linter::MemoryBudget,
) -> Box<dyn RowsUseCase> {
    let kit = LocalInstruments::default();
    let headings = SdkHeadings {
        named: schemas(&languages.metadata),
        check: ryo_ryoql::CheckService::<SdkCheck<_>>::new(
            ryo_ryoql::SyntaxService::<SdkSyntax<_>>::new(kit.clone()),
            Default::default(),
            Ops::new(kit.clone()),
            kit.clone(),
        ),
        lower: lower_service(&kit),
    };
    let skips = exclusions(&languages.metadata);
    let listed = skips.clone();
    let listing_kit = kit.clone();
    let session_kit = kit.clone();
    let lint = Box::new(move |bytes| {
        let kit = &session_kit;
        let skips = skips.clone();
        let disk_kit = kit.clone();
        let guard = ryo_lint::outbound::budget::factory::resident_memory(
            ryo_lint::outbound::memory::factory::sysinfo(memory, kit.clone()),
            bytes, kit.clone(),
        );
        compose(
            languages.clone(),
            scheduler.clone(),
            workers,
            Arc::new(ryo::linter::cache::off()),
            guard,
            Arc::new(ryo_lint::outbound::session_report::factory::off(kit.clone())),
            kit.clone(),
            Stores::new(Pool::new(kit.clone()), kit.clone()),
            Box::new(move |root, given| disk(root, given, &skips, &ryo::linter::cache::off(), disk_kit.clone())),
        )
    });
    Box::new(ryo_lint::inbound::use_cases::rows::use_case::RowsUseCaseImpl::new(
        ryo_lint::inbound::use_cases::rows::use_case::RowsPorts {
            headings: Arc::new(headings),
            instruments: kit.clone(),
            disk: Box::new(move |root| disk(root, vec![], &listed, &ryo::linter::cache::off(), listing_kit.clone())),
            lint,
            memory: Arc::new(ryo_lint::outbound::memory::factory::sysinfo(memory, kit.clone())),
        },
    ))
}
/// Finding 6, M3.9/M3.14. Lint attaches the ordinal once (sdk/src/resources/query/run/schemas.rs:39-65).
fn run(rows: &dyn RowsUseCase, request: ryo::query::RunRequest) -> Result<ryo::query::RunReport, ryo::query::RunError> {
    rows.rows(request)
}
/// Supply an upstream refusal to check the SDK forwards its typed payload.
struct RefusedRows;
impl RowsUseCase for RefusedRows {
    fn rows(&self, _: ryo::query::RunRequest) -> Result<ryo::query::RunReport, ryo::query::RunError> {
        Err(ryo::query::RunError::TooLarge { size: 7_u64.into(), budget: 2_u64.into() })
    }
}
/// The SDK row entry preserves both sizes supplied by the local double.
fn too_large(request: ryo::query::RunRequest) {
    let Err(ryo::query::RunError::TooLarge { size, budget }) = run(&RefusedRows, request) else {
        panic!("expected the supplied refusal");
    };
    assert_eq!((size, budget), (7_u64.into(), 2_u64.into()));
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
fn stores(languages: ryo::linter::LanguageRegistrations, pool: ryo::linter::WorkerPool, directory: PathBuf) -> ryo::linter::Linter {
    let _one_call = ryo::linter::cache::off();
    let _again = ryo::linter::cache::memory();
    ryo::linter::Linter::new(languages, pool, ryo::linter::cache::at(directory))
}
/// Ledger L49 (proof) and owner D6: the metered images keep a clone of the line report and the kit and pass both.
/// M3.23, sdk/src/resources/linter/lint/composition.rs:17 (2a207464c).
fn metered<K: Instruments>(
    languages: ryo::linter::LanguageRegistrations<K>,
    pool: ryo::linter::WorkerPool,
    directory: PathBuf,
    kit: K,
) -> (
    ryo::linter::Linter,
    ryo_lint::outbound::session_report::adapters::check_session_line::adapter::CheckSessionLineAdapter<K>,
) {
    let report = ryo::linter::report::check_session_line_with(kit.clone());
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
    let width: ryo::linter::Count = ryo::linter::Count::from(glob.as_ref().len());
    (error.kind, error.span, usize::from(width))
}
/// The walk's skip of a store beneath and outside the root, for the restated `store_skip` cases (tests.tsv rows 58-65).
/// M3.23, sdk/src/resources/linter/lint/walk.rs:64-113 (2a207464c).
fn skips() {
    cache_identity::skips();
}

/// Findings 1 and 6, named language input to both checkers (query/run/schemas.rs:25-35).
fn schemas(languages: &ryo_language::Languages) -> Vec<ryo_ryoql::NamedRelationSchema> {
    languages
        .0
        .iter()
        .flat_map(|c| c.walk().named_declarations())
        .map(|relation| ryo_ryoql::NamedRelationSchema {
            name: ryo_relations::RelationName::from(relation.name.to_string()),
            columns: relation
                .columns
                .iter()
                .map(|c| ryo_table::ShapeColumn {
                    name: ryo_table::ColumnName::from(c.name.to_string()),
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
            .map_err(|e| ryo_lint::Message::from(ryo_ryoql::RefusedQuery::from(e).to_string()))?;
        let judged = self
            .lower
            .judge(&checked, &ryo_relations::KindVocabularies(Vec::new()))
            .map_err(|error| ryo_lint::Message::from(match error {
                ryo_plan::PlanError::Refused(check) => ryo_ryoql::RefusedQuery::from(check).to_string(),
                other => other.to_string(),
            }))?;
        Ok(judged.headings.into_iter().map(|c| ryo_lint::Heading::from(String::from(c))).collect())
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
    languages: ryo::linter::LanguageRegistrations<K>,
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

/// Project the supplied registrations into the ordered scope passed to lint by SDK composition.
fn sdk_scope_languages(languages: &ryo_language::Languages) -> Arc<[ryo_lint::ScopeLanguage]> {
    languages
        .0
        .iter()
        .map(|c| ryo_lint::ScopeLanguage {
            name: c.name().clone(),
            build: c.build().clone(),
            configuration: ryo_lint::ScopeConfiguration::from(<&str>::from(c.walk().configuration_identity()).to_owned()),
        })
        .collect()
}

/// The SDK copies the identity bytes supplied by each registered walk into its scope input.
fn scope_frame(languages: &ryo_language::Languages) {
    let entries = sdk_scope_languages(languages);
    assert_eq!(entries.len(), languages.0.len());
    for (entry, connection) in entries.iter().zip(&languages.0) {
        assert_eq!(entry.configuration.as_ref().as_bytes(), <&str>::from(connection.walk().configuration_identity()).as_bytes());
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
    fn keep(&self, call: Box<dyn ryo_lint::KeptCall + '_>, changed: &mut dyn FnMut(&mut dyn FnMut(ryo_lint::ListedNumber, ryo_cache::KeptScope))) {
        self.inner.keep(call, changed);
    }
}
impl<C: KeptRunPort> KeptRun for CallersStore<C> {
    fn skipped(&self, root: &ryo_language::RootPath) -> ryo_corpus::SkippedDirectories {
        ryo_corpus::SkippedDirectories(store_skip(&self.directory, Path::new(root.as_ref())).into_iter().collect())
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
    languages: ryo::linter::LanguageRegistrations,
    pool: ryo::linter::WorkerPool,
    request: ryo::linter::LintRequest,
) -> Vec<Result<ryo::linter::LintReport, ryo::linter::LintError>> {
    let caller = CallersStore { inner, directory };
    ryo::linter::Linter::new(languages, pool, caller).lint(vec![request])
}

/// Capture batches so the test can inspect the SDK's forwarding order.
struct LocalLint {
    batches: std::sync::Mutex<Vec<Vec<ryo_lint::LintRequest>>>,
    report: ryo_lint::LintReport,
}
impl LintUseCase for LocalLint {
    fn lint(&self, requests: Vec<ryo_lint::LintRequest>) -> Vec<Result<ryo_lint::LintReport, ryo_lint::LintError>> {
        self.batches.lock().unwrap().push(requests);
        vec![Ok(self.report.clone()), Err(ryo_lint::LintError::Execution { reason: "refused".to_owned().into() })]
    }
}

/// Exercise the SDK implementation directly using only local test doubles.
fn measured_lint_forwards_one_ordered_batch(mut first: ryo_lint::LintRequest, mut last: ryo_lint::LintRequest,
    report: ryo_lint::LintReport) {
    first.root = PathBuf::from("first");
    first.rules.clear();
    last.root = PathBuf::from("last");
    let subject = Measured {
        inner: LocalLint { batches: Default::default(), report: report.clone() },
        kit: LocalInstruments::default(),
    };
    assert!(subject.lint(Vec::new()).is_empty());
    assert!(subject.inner.batches.lock().unwrap().is_empty());
    assert!(subject.kit.0.lock().unwrap().is_empty());
    let answers = subject.lint(vec![first, last]);
    let batches = subject.inner.batches.lock().unwrap();
    let [batch] = batches.as_slice() else { panic!("expected one call") };
    let [first, last] = batch.as_slice() else { panic!("expected two requests") };
    assert!(first.rules.is_empty());
    assert_eq!(first.root, PathBuf::from("first"));
    assert_eq!(last.root, PathBuf::from("last"));
    let [Ok(actual), Err(ryo_lint::LintError::Execution { reason })] = answers.as_slice() else {
        panic!("expected report then refusal");
    };
    assert_eq!(actual, &report);
    assert_eq!(reason.as_ref(), "refused");
    let events = subject.kit.0.lock().unwrap();
    let [Measurement::Enter(start), Measurement::Leave(end, counts)] = events.as_slice() else {
        panic!("expected one completed measurement");
    };
    assert_eq!(*start, PointName::from("sdk.linter.lint"));
    assert_eq!(start, end);
    assert_eq!(counts.as_slice(), row_counts(2.into(), 2.into()));
}

/// Keep completed measurements on the kit shared with the public constructor.
#[derive(Clone, Default)]
struct LocalInstruments(Arc<std::sync::Mutex<Vec<Measurement>>>);
/// Preserve each entry so the test can detect an unfinished point.
enum Measurement {
    /// Opened point on the shared kit.
    Enter(PointName),
    /// Completed point with the observed input and output counts.
    Leave(PointName, Vec<MeasurementCount>),
}
impl Instruments for LocalInstruments {
    type Start = PointName;
    fn enter(&self, point: PointName) -> PointName {
        self.0.lock().unwrap().push(Measurement::Enter(point));
        point
    }
    fn leave(&self, point: PointName, counts: &[MeasurementCount]) {
        self.0.lock().unwrap().push(Measurement::Leave(point, counts.to_vec()));
    }
    fn outcome(&self, _: PointName, _: instrumentation::OutcomeName) {}
}

/// Count completed jobs after invoking the supplied worker.
#[derive(Debug, Default)]
struct LocalScheduler(std::sync::atomic::AtomicUsize);
impl ryo_scheduler::SchedulerPort for LocalScheduler {
    fn run(&self, workers: &mut [Box<dyn FnMut(ryo_scheduler::JobNumber) + Send + '_>],
           count: ryo_scheduler::JobCount) -> Result<(), ryo_scheduler::SchedulerError> {
        let width = workers.len();
        if width == 0 { return Err(ryo_scheduler::SchedulerError::NoWorkers); }
        for job in 0..u32::from(count) {
            workers[job as usize % width](job.into());
            self.0.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        }
        Ok(())
    }
    fn on_owner(&self, job: &mut (dyn FnMut() + Send)) -> Result<(), ryo_scheduler::SchedulerError> {
        job();
        Ok(())
    }
}

/// Lint a runnable file on the supplied scheduler and observe both SDK measurements on the caller's kit.
fn local_ports(languages: ryo::linter::LanguageRegistrations<LocalInstruments>, request: ryo_lint::LintRequest) {
    let kit = LocalInstruments::default();
    let scheduler = Arc::new(LocalScheduler::default());
    let pool = ryo::linter::WorkerPool::over(scheduler.clone(), 1_u32.into());
    let linter = ryo::linter::Linter::instrumented(languages, pool, ryo::linter::cache::off(),
        kit.clone(), ryo::linter::report::off());
    assert!(matches!(linter.lint(vec![request]).as_slice(), [Ok(_)]));
    assert!(scheduler.0.load(std::sync::atomic::Ordering::Relaxed) > 0);
    let completed = kit.0.lock().unwrap();
    for (name, expected) in [("sdk.linter.new", Vec::new()), ("sdk.linter.lint", row_counts(1.into(), 1.into()).to_vec())] {
        let point = PointName::from(name);
        let entries = completed.iter().filter(|m| matches!(m, Measurement::Enter(p) if *p == point)).count();
        assert_eq!(entries, 1);
        let rows: Vec<_> = completed.iter().filter_map(|m| match m {
            Measurement::Leave(p, counts) if *p == point => Some(counts.as_slice()),
            _ => None,
        }).collect();
        assert_eq!(rows, [expected.as_slice()]);
    }
}
/// Size and build the caller's actual pool through composition (lint/entry.rs:92–97).
fn sized_pool(workers: ryo::linter::Workers, machine: ryo_scheduler::WorkerCount) -> ryo::linter::WorkerPool {
    use ryo_scheduler::inbound::use_cases::workers_to_start::{interface::WorkersToStartUseCase, use_case::WorkersToStartUseCaseImpl};
    let kit = LocalInstruments::default();
    let started = WorkersToStartUseCaseImpl::new(machine, kit.clone())
        .workers_to_start(ryo_scheduler::WorkersAsked::from(workers.0.get()));
    let scheduler = ryo_scheduler::outbound::scheduler::factory::rayon(started, kit);
    ryo::linter::WorkerPool::over(Arc::new(scheduler), started)
}
/// SDK-only report adapters can read both node-event fields (session/entry.rs:404).
fn node_counts(tally: &ryo::linter::report::RoundTally) -> (usize, usize) {
    (usize::from(tally.step_runs), usize::from(tally.nodes_made))
}

/// Typed provider registration shared by the SDK wiring and the composition witness.
pub mod registration {
    use ryo_execute::inbound::use_cases::scan::use_case::{ScanEnv, ScanUseCaseImpl};
    use ryo_execute::{ScanResult, WholeFileOpeners, WholeFileWorker, WorkerFile};
    use ryo_language::LanguageNumber;
    use instrumentation::Instruments;
    use ryo_table::StoreFactory;
    use std::sync::Arc;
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
        fn includes_expansions(
            &self,
            relation: ryo_relations::Relation,
        ) -> ryo_relations::Expansions {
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
            &self,
            path: ryo_language::SourcePath<'_>,
            naming: ryo_language::LanguageNaming,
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

    /// Retain one typed reader and the injected execution service across this job's files (check_session.rs:989).
    struct RegisteredWorker<'s, E, R> {
        /// Supplies the run, pass, locator and instruments used by this visit.
        service: &'s ScanUseCaseImpl<E>,
        /// Keeps the provider's concrete reader state between files.
        reader: R,
    }

    impl<E: ScanEnv, R: ryo_language::TypedReader>
        WholeFileWorker<<E::Stores as StoreFactory>::Store, E::Locate>
        for RegisteredWorker<'_, E, R>
    {
        fn scan(
            &mut self,
            file: WorkerFile<'_, '_, <E::Stores as StoreFactory>::Store, E::Locate>,
        ) -> ScanResult {
            file.visit_with(self.service, &mut self.reader)
        }
    }

    /// One registered provider opens its reader before whole-file dispatch erases the worker type.
    trait Entry<E: ScanEnv>: Send + Sync {
        fn open<'s>(
            &'s self,
            service: &'s ScanUseCaseImpl<E>,
        ) -> Box<dyn WholeFileWorker<<E::Stores as StoreFactory>::Store, E::Locate> + 's>;
    }

    impl<
        E: ScanEnv,
        W: ryo_language::inbound::use_cases::walk::interface::WalkUseCase,
        I: instrumentation::Instruments,
    > Entry<E> for ryo_language::NumberedWalk<W, I>
    {
        fn open<'s>(
            &'s self,
            service: &'s ScanUseCaseImpl<E>,
        ) -> Box<dyn WholeFileWorker<<E::Stores as StoreFactory>::Store, E::Locate> + 's> {
            Box::new(RegisteredWorker {
                service,
                reader: self.open_typed(),
            })
        }
    }

    /// The SDK can retain its metadata and the same walk's opener at equal registration ordinals.
    pub struct Entries<E: ScanEnv>(Vec<Arc<dyn Entry<E>>>);

    impl<E: ScanEnv> WholeFileOpeners<E> for Entries<E> {
        fn open<'s>(
            &'s self,
            language: LanguageNumber,
            service: &'s ScanUseCaseImpl<E>,
        ) -> Box<dyn WholeFileWorker<<E::Stores as StoreFactory>::Store, E::Locate> + 's> {
            self.0[u32::from(language) as usize].open(service)
        }
    }

    impl<E: ScanEnv> Clone for Entries<E> {
        fn clone(&self) -> Self {
            Self(self.0.clone())
        }
    }
    /// Production LanguageRegistrations<K> holds this bundle at the SDK's concrete scan environment.
    pub struct RegisteredProviders<E: ScanEnv> {
        /// Ordered metadata used by validation, scope identity and corpus discovery.
        pub metadata: ryo_language::Languages,
        /// Worker openers at the identical provider ordinals.
        pub entries: Entries<E>,
    }
    impl<E: ScanEnv> Default for RegisteredProviders<E> {
        fn default() -> Self {
            Self {
                metadata: Default::default(),
                entries: Entries(Vec::new()),
            }
        }
    }
    impl<E: ScanEnv> Clone for RegisteredProviders<E> {
        fn clone(&self) -> Self {
            Self {
                metadata: self.metadata.clone(),
                entries: self.entries.clone(),
            }
        }
    }
    impl<E: ScanEnv> ryo_language::LanguageRegistration for RegisteredProviders<E> {
        type Registered = LanguageNumber;
        fn register<
            W: ryo_language::inbound::use_cases::walk::interface::WalkUseCase,
            I: Instruments,
            P: ryo_language::ProjectEngine + 'static,
        >(
            &mut self,
            name: ryo_relations::LanguageName,
            build: ryo_language::LanguageBuild,
            walk: ryo_language::NumberedWalk<W, I>,
            project: P,
        ) -> LanguageNumber {
            let ordinal = u32::try_from(self.entries.0.len()).unwrap().into();
            let walk = Arc::new(walk);
            let metadata = ryo_language::LanguageConnection::new(
                name,
                build,
                SharedWalk(walk.clone()),
                project,
            );
            self.metadata.0.push(metadata);
            self.entries.0.push(walk);
            ordinal
        }
    }
}
// End typed provider registration.
/// An SDK caller reads the completed round without naming the inbound crate.
struct CallerReport(std::sync::Mutex<Vec<ryo::linter::report::RoundTally>>);
impl ryo::linter::report::SessionReportPort for CallerReport {
    fn round(&self, tally: &ryo::linter::report::RoundTally) {
        self.0.lock().unwrap().push(tally.clone());
    }
}

/// The actual SDK bundle implements the public registrar with a checked ordinal.
fn register_public<K: Instruments, W: ryo_language::inbound::use_cases::walk::interface::WalkUseCase,
    I: Instruments, P: ryo_language::ProjectEngine + 'static>(bundle: &mut ryo::linter::LanguageRegistrations<K>,
    name: ryo_relations::LanguageName, build: ryo_language::LanguageBuild,
    walk: ryo_language::NumberedWalk<W, I>, project: P) -> ryo_language::LanguageNumber {
    ryo_language::LanguageRegistration::register(bundle, name, build, walk, project)
}


/// A provider's public registration feeds the same bundle to production lint and keeps its first ordinal.
fn registered_lint<K: Instruments, W: ryo_language::inbound::use_cases::walk::interface::WalkUseCase,
    I: Instruments, P: ryo_language::ProjectEngine + 'static>(
    name: ryo_relations::LanguageName, build: ryo_language::LanguageBuild, walk: ryo_language::NumberedWalk<W, I>,
    project: P, pool: ryo::linter::WorkerPool, kit: K, request: ryo::linter::LintRequest,
) -> ryo::linter::LintReport {
    let mut languages = ryo::linter::LanguageRegistrations::default();
    let ordinal = register_public(&mut languages, name, build, walk, project);
    assert_eq!(u32::from(ordinal), 0);
    let linter = ryo::linter::Linter::instrumented(languages, pool, ryo::linter::cache::off(),
        kit, ryo::linter::report::off());
    let mut replies = linter.lint(vec![request]);
    assert_eq!(replies.len(), 1);
    replies.pop().unwrap().unwrap()
}

/// The two counters this Ryo operation reports.
fn row_counts(input: instrumentation::CountAmount, output: instrumentation::CountAmount) -> [MeasurementCount; 2] {
    use instrumentation::count_literal;
    [
        MeasurementCount { name: count_literal(b"rows_in"), value: input },
        MeasurementCount { name: count_literal(b"rows_out"), value: output },
    ]
}
