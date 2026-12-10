// ignore: idiomatic.arch/file-length - Cohesive single production composition root for Linter and query::run, owning the static environment bindings, disk corpus switcher, per-worker reader bridge, and single compose(..) wiring.

//! The wiring of `query run`: takes opened connections and supplied parts, constructs the full
//! static-dispatch production stack once, and exposes [`Linter`], [`WorkerPool`], and `query::run`
//! builders.

use super::connections::{DefaultScheduler, QueryRunConnections};
use super::types::{Linter, WorkerPool};
use crate::domain::cache::types::{KeptRun, SharedKeptRun};
use crate::domain::capacity::types::{ClosedSpreadScheduler, SharedScheduler, Workers};
use crate::domain::language::types::LanguageRegistrations;
use crate::domain::wiring::types::{Measured, SdkCheckEnv, SdkLowerEnv, SdkPoint, SdkSyntaxEnv};
use core::fmt;
use core::marker::PhantomData;
use instrumentation::{Instruments, Off as InstrumentsOff, PointName};
use ryo_engine::{
    ClausesService, CrossFileEnv, CrossFileParts, CrossFileService, MissingContribution,
    PriceService, ProjectPopulation, RuleBudget, Scan as _, ScanEnv, ScanParts, ScanResult,
    ScanService, ScreenEnv, ScreenParts, ScreenService, ScreeningPassEnv, ScreeningPassService,
    UnboundedBudget, WholeFileOpeners, WholeFileWorker, WitnessRunService, WorkerFile,
};
use ryo_language::{
    ByteSlice, Bytes, Demand, Dictionary, FactAnswer, FactSource, FileCompleteness, FilePath,
    FileProject, FileRows, FillCompleteness, LanguageConnection, LanguageNumber, LanguagePort as _,
    LanguagePortService, Languages, NamedRequest, NumberedConsumer, NumberedFile, NumberedReader,
    ObservedEntryState, Relation, RenderOutcome, RenderRequest, RootPath, SymbolTableService,
    Symbols, TableFill, ToolMessage, TypedReader, VisitRequest, WalkError,
};
use ryo_operators::{
    CompareService, KernelsService, OperatorCatalogService, PrepareService, RunService,
    StopsService,
};
use ryo_plan::lower::service::LowerParts;
use ryo_plan::partition::service::PartitionService;
use ryo_plan::passes::service::PassesService;
use ryo_plan::{Lower as _, LowerService, PlanError};
use ryo_programs::bind::service::BindEnv;
use ryo_programs::load::service::LoadEnv;
use ryo_programs::{BindService, LoadService};
use ryo_query::inbound::use_cases::query::interface::QueryUseCase;
use ryo_query::inbound::use_cases::rows::interface::RowsUseCase as _;
use ryo_query::outbound::corpus::types::{
    CorpusEntry, CorpusInventory, CorpusListing, FileExecutable, FileStat, FileVersion,
    OriginatingRoot, RootState,
};
use ryo_query::outbound::query_headings::types::Heading;
use ryo_query::outbound::scheduler::types::{JobNumber, Spread, WorkersAsked};
use ryo_query::{
    CachePort, Corpus, CorpusError, CorpusPort, LoadPort, MemoryBudget, MemoryBytes, MemoryPort,
    Message, PathGlobsPort, QueryError, QueryHeadingsError, QueryHeadingsPort, QueryReport,
    QueryRequest, ReadFailure, Refusal, RefusalPort, RequestHosts, ResidentBudget, RowsError,
    RunReport, RunRequest, SchedulerCrossFileSpread, SchedulerError, SchedulerPort,
    SessionReportPort, SkippedDirectories, WorkerCount,
};
use ryo_relations::{
    CatalogService, DescriptionService, FieldWord, FixedName, HostedRelation, KindVocabularies,
    KindVocabulary, KindWord, RelationName, TermsService,
};
use ryo_ryoql::syntax::service::root as query_root;
use ryo_ryoql::{
    Check as _, CheckService, NamedRelationSchema, ParseService, QueryRequest as RyoQlCheckRequest,
    RefusedKind, RefusedQuery, RyoQlQuery, SyntaxService,
};
use ryo_store::{ColumnPoolService, PackedTable, Store, Stores};
use ryo_table::{ColumnName, Count, ShapeColumn};
use ryo_tree::{FileTree, LocateService};
use ryo_validate::inbound::use_cases::validate::interface::ValidateUseCase;
use ryo_validate::{ValidateError, ValidateRequest};
use std::collections::BTreeMap;
use std::path::Path;
use std::sync::{Arc, Mutex, PoisonError, RwLock};

impl SchedulerPort for DefaultScheduler {
    fn spread<J, T, F>(&self, jobs: Vec<J>, work: F) -> Result<Spread<T>, SchedulerError>
    where
        J: Send,
        T: Send,
        F: Fn(JobNumber, J) -> T + Sync,
    {
        ryo_query::outbound::scheduler::factory::rayon_over(self.connection.clone(), InstrumentsOff)
            .spread(jobs, work)
    }

    fn on_owner<T, F>(&self, work: F) -> Result<T, SchedulerError>
    where
        T: Send,
        F: FnOnce() -> T + Send,
    {
        ryo_query::outbound::scheduler::factory::rayon_over(self.connection.clone(), InstrumentsOff)
            .on_owner(work)
    }
}

impl From<Workers> for WorkerPool {
    fn from(workers: Workers) -> Self {
        build_workers_pool(workers)
    }
}

impl WorkerPool {
    /// Wraps a caller-supplied [`SchedulerPort`] and worker count without building a new pool.
    #[must_use = "pass the WorkerPool into Linter::new, Linter::instrumented, or query::run"]
    pub fn over<S>(scheduler: S, workers: WorkerCount) -> WorkerPool<S>
    where
        S: SchedulerPort + 'static,
    {
        WorkerPool {
            scheduler: Arc::new(scheduler),
            workers,
        }
    }

    /// Builds a Rayon worker pool using Rayon's default thread count and instruments it with `kit`.
    ///
    /// # Errors
    ///
    /// Returns [`SchedulerError`] if the underlying Rayon pool cannot be created or initialized.
    pub fn try_default<I>(kit: I) -> Result<WorkerPool<impl SchedulerPort>, SchedulerError>
    where
        I: Instruments,
    {
        build_default_pool(kit)
    }

    /// Builds a single-worker pool that runs every job inline on the calling thread.
    #[must_use = "pass the WorkerPool into Linter::new, Linter::instrumented, or query::run"]
    pub fn current_thread<I>(kit: I) -> WorkerPool<impl SchedulerPort>
    where
        I: Instruments,
    {
        build_current_thread_pool(kit)
    }
}

/// Builds a [`WorkerPool`] sized once from `workers`.
fn build_workers_pool(workers: Workers) -> WorkerPool {
    let raw = u32::try_from(workers.0.get()).unwrap_or(u32::MAX);
    WorkerPool {
        scheduler: Arc::new(DefaultScheduler::for_workers(WorkersAsked::from(raw))),
        workers: WorkerCount::from(raw),
    }
}

/// Builds a default Rayon [`WorkerPool`] instrumented with `kit`, checking initialization up front.
fn build_default_pool<I>(kit: I) -> Result<WorkerPool<impl SchedulerPort>, SchedulerError>
where
    I: Instruments,
{
    let connection = ryo_query::outbound::scheduler::factory::SharedPoolConnection::new(
        WorkersAsked::from(0_u32),
    );
    let scheduler = ryo_query::outbound::scheduler::factory::rayon_over(connection, kit);
    scheduler.on_owner(|| ())?;
    Ok(WorkerPool {
        scheduler: Arc::new(scheduler),
        workers: WorkerCount::from(2_u32),
    })
}

/// Builds a single-thread [`WorkerPool`] running jobs inline on the calling thread.
fn build_current_thread_pool<I>(kit: I) -> WorkerPool<impl SchedulerPort>
where
    I: Instruments,
{
    WorkerPool {
        scheduler: Arc::new(ryo_query::outbound::scheduler::factory::sequential(kit)),
        workers: WorkerCount::from(1_u32),
    }
}

/// Concrete SDK store factory backed by `ryo_store`.
type SdkStores<K> = Stores<ColumnPoolService<K>, K>;

/// Concrete worker store type yielded by [`SdkStores`].
type SdkWorkerStore<K> = Store<ColumnPoolService<K>, K>;

/// Concrete project population type shared by `ScanService` and `CrossFileService`.
type SdkProjectPopulation<K> = ProjectPopulation<PackedTable, K, SymbolTableService>;

/// Concrete operator runner type wired into scan and cross-file services.
type SdkRun<K> = RunService<KernelsService<CompareService<K>, K>, StopsService<K>, K>;

/// Concrete operator preparer type wired into program loading and binding.
type SdkPrepare<K> = PrepareService<KernelsService<CompareService<K>, K>, K>;

/// Concrete cross-file service specialized for the SDK composition root.
type SdkCrossFileService<K, B, CS, M> = CrossFileService<SdkCrossFileEnv<K, B, CS, M>>;

/// Static [`LoadEnv`] binding parsing, lowering, preparation, terms, and kit `K`.
#[derive(Debug)]
struct SdkLoadEnv<K>(PhantomData<K>);

impl<K: Instruments> LoadEnv for SdkLoadEnv<K> {
    type Parse = ParseService<SyntaxService<SdkSyntaxEnv<K>>, K>;
    type Lower = LowerService<SdkLowerEnv<K>>;
    type Prepare = SdkPrepare<K>;
    type Terms = TermsService;
    type Instruments = K;
}

/// Static [`BindEnv`] binding lowering, preparation, relation catalog, and kit `K`.
#[derive(Debug)]
struct SdkBindEnv<K>(PhantomData<K>);

impl<K: Instruments> BindEnv for SdkBindEnv<K> {
    type Lower = LowerService<SdkLowerEnv<K>>;
    type Prepare = SdkPrepare<K>;
    type Catalog = CatalogService;
    type Instruments = K;
}

/// Static [`ScreenEnv`] binding pricing, clauses, witness checks, and static catalogs.
#[derive(Debug)]
struct SdkScreenEnv<K>(PhantomData<K>);

impl<K: Instruments> ScreenEnv for SdkScreenEnv<K> {
    type Price = PriceService<K>;
    type Clauses = ClausesService<K>;
    type WitnessRun = WitnessRunService<K>;
    type Compare = CompareService<K>;
    type Catalog = CatalogService;
    type Description = DescriptionService;
    type Operators = OperatorCatalogService<K>;
    type Instruments = K;
}

/// Static [`ScreeningPassEnv`] binding the screen service, symbol table, and kit `K`.
#[derive(Debug)]
struct SdkPassEnv<K>(PhantomData<K>);

impl<K: Instruments> ScreeningPassEnv for SdkPassEnv<K> {
    type Screen = ScreenService<SdkScreenEnv<K>>;
    type Symbols = SymbolTableService;
    type Instruments = K;
}

/// Static [`ScanEnv`] binding all scan collaborators, stores, and per-worker language openers.
#[derive(Debug)]
struct SdkScanEnv<K>(PhantomData<K>);

impl<K: Instruments> ScanEnv for SdkScanEnv<K> {
    type Host = RequestHosts;
    type Project = SdkProjectPopulation<K>;
    type Stores = SdkStores<K>;
    type Locate = LocateService<K>;
    type Openers = RegisteredOpeners;
    type ScreeningPass = ScreeningPassService<SdkPassEnv<K>>;
    type Run = SdkRun<K>;
    type Bind = BindService<SdkBindEnv<K>>;
    type PrepareScreens = ScreenService<SdkScreenEnv<K>>;
    type Catalog = CatalogService;
    type Terms = TermsService;
    type Operators = OperatorCatalogService<K>;
    type Symbols = SymbolTableService;
    type Instruments = K;
}

/// Static [`CrossFileEnv`] parameterized over kit `K`, rule budget `B`, closed-spread scheduler
/// `CS`, and missing-contribution resolver `M`.
#[derive(Debug)]
struct SdkCrossFileEnv<K, B, CS, M> {
    /// Measuring kit type marker.
    kit: PhantomData<K>,
    /// Rule budget type marker.
    budget: PhantomData<B>,
    /// Closed-spread scheduler type marker.
    scheduler: PhantomData<CS>,
    /// Missing-contribution resolver type marker.
    missing: PhantomData<M>,
}

impl<K, B, CS, M> CrossFileEnv for SdkCrossFileEnv<K, B, CS, M>
where
    K: Instruments,
    B: RuleBudget,
    CS: SchedulerPort,
    M: MissingContribution,
{
    type Host = RequestHosts;
    type Language = LanguagePortService<K>;
    type Stores = SdkStores<K>;
    type Catalog = CatalogService;
    type Description = DescriptionService;
    type Operators = OperatorCatalogService<K>;
    type Symbols = SymbolTableService;
    type Run = SdkRun<K>;
    type Locate = LocateService<K>;
    type Spread = SchedulerCrossFileSpread<CS, K>;
    type Budget = B;
    type Missing = M;
    type Instruments = K;
}

/// Sized forwarding wrapper allowing a borrowed `&mut dyn FactSource` to satisfy
/// `NumberedConsumer::consume<F: FactSource>` (which requires `F: Sized`).
struct BorrowedFactSource<'a>(
    // ignore: idiomatic.arch/no-dyn-trait - heterogeneous language-plugin boundary returned by NumberedReader::visit
    // ignore: idiomatic.arch/static-domain-interfaces - FactSource is erased across heterogeneous registered languages by NumberedReader::visit
    &'a mut dyn FactSource,
);

impl FactSource for BorrowedFactSource<'_> {
    fn completeness(&self) -> FileCompleteness {
        self.0.completeness()
    }

    fn fill(
        &mut self,
        relation: Relation,
        demand: &Demand,
        words: &mut Dictionary,
        // ignore: idiomatic.arch/no-dyn-trait - FactSource contract boundary
        out: &mut dyn TableFill,
    ) -> FactAnswer {
        self.0.fill(relation, demand, words, out)
    }

    fn fills_are_complete(&mut self) -> FillCompleteness {
        self.0.fills_are_complete()
    }

    fn named(
        &mut self,
        request: NamedRequest<'_, '_>,
        // ignore: idiomatic.arch/no-dyn-trait - FactSource contract boundary
        out: &mut [&mut dyn TableFill],
    ) -> Vec<Result<FileRows, WalkError>> {
        self.0.named(request, out)
    }

    fn notes(&mut self, tree: &FileTree, bytes: ByteSlice<'_>, out: &mut Bytes) {
        self.0.notes(tree, bytes, out);
    }

    fn render(
        &mut self,
        request: RenderRequest<'_>,
        words: &mut Dictionary,
    ) -> Result<RenderOutcome, WalkError> {
        self.0.render(request, words)
    }
}

/// Reader adapter bridging an erased per-worker [`NumberedReader`] onto [`TypedReader`].
struct WorkerReader<'s> {
    /// Opened per-language reader reused across every file scanned by this worker, or `None` when
    /// an out-of-range ordinal was requested.
    // ignore: idiomatic.arch/no-dyn-trait - heterogeneous language-plugin boundary returned by WalkEngine::open
    // ignore: idiomatic.arch/static-domain-interfaces - NumberedReader is erased across heterogeneous registered languages by WalkEngine::open
    inner: Option<Box<dyn NumberedReader + 's>>,
}

impl TypedReader for WorkerReader<'_> {
    fn visit(
        &mut self,
        visit: VisitRequest<'_>,
        tree: &mut FileTree,
        symbols: &mut Symbols,
        consume: &mut impl NumberedConsumer,
    ) -> Result<(), WalkError> {
        let Some(reader) = self.inner.as_mut() else {
            return Err(WalkError::Unsupported);
        };
        reader.visit(visit, tree, symbols, &mut |file, syms| {
            let mut bridged = BorrowedFactSource(file.facts);
            let sized = NumberedFile {
                tree: file.tree,
                words: file.words,
                fact_words: file.fact_words,
                named_words: file.named_words,
                fields: file.fields,
                completeness: file.completeness,
                notes: file.notes,
                facts: &mut bridged,
            };
            consume.consume(sized, syms);
        })
    }
}

/// Opened per-worker handle retaining one language reader across files.
struct RegisteredWorker<'s, K: Instruments> {
    /// Borrowed scan service receiving each file visit.
    scan: &'s ScanService<SdkScanEnv<K>>,
    /// Retained per-worker language reader.
    reader: WorkerReader<'s>,
}

impl<K: Instruments>
    WholeFileWorker<SdkWorkerStore<K>, LocateService<K>, RequestHosts, SdkProjectPopulation<K>>
    for RegisteredWorker<'_, K>
{
    fn scan<O>(
        &mut self,
        file: WorkerFile<
            '_,
            '_,
            SdkWorkerStore<K>,
            LocateService<K>,
            RequestHosts,
            SdkProjectPopulation<K>,
            O,
        >,
    ) -> ScanResult
    where
        O: FileProject,
    {
        self.scan.visit_file(file, &mut self.reader)
    }
}

/// Registry opening one retained per-worker language reader per registered [`LanguageNumber`].
#[derive(Clone, Debug)]
struct RegisteredOpeners {
    /// Registered language connections indexed by [`LanguageNumber`].
    registered: Arc<[LanguageConnection]>,
}

impl RegisteredOpeners {
    /// Builds an opener registry over the registered language connections in ordinal order.
    #[must_use = "pass RegisteredOpeners into ScanParts"]
    fn new(registered: Vec<LanguageConnection>) -> Self {
        Self {
            registered: Arc::from(registered),
        }
    }
}

impl<K: Instruments>
    WholeFileOpeners<
        SdkWorkerStore<K>,
        LocateService<K>,
        RequestHosts,
        SdkProjectPopulation<K>,
        ScanService<SdkScanEnv<K>>,
    > for RegisteredOpeners
{
    type Worker<'s>
        = RegisteredWorker<'s, K>
    where
        Self: 's,
        ScanService<SdkScanEnv<K>>: 's;

    fn open<'s>(
        &'s self,
        number: LanguageNumber,
        scan: &'s ScanService<SdkScanEnv<K>>,
    ) -> Self::Worker<'s> {
        let index = usize::try_from(u32::from(number)).unwrap_or(usize::MAX);
        let reader = WorkerReader {
            inner: self
                .registered
                .get(index)
                .map(|connection| connection.walk().open()),
        };
        RegisteredWorker { scan, reader }
    }
}

/// Factory trait constructing a disk-backed [`CorpusPort`] for a given [`RootPath`].
pub(crate) trait DiskCorpusFactory: Send + Sync {
    /// Concrete disk corpus adapter constructed for one root.
    type Corpus: CorpusPort;

    /// Builds a fresh disk corpus rooted at `root`.
    fn create_corpus(&self, root: RootPath) -> Self::Corpus;
}

/// Active disk corpus bound to one repository root.
struct ActiveDiskCorpus<C> {
    /// Bound repository root.
    root: RootPath,
    /// Concrete disk corpus adapter for `root`.
    corpus: C,
}

/// Per-root switchable [`CorpusPort`] and [`MissingContribution`] bridge allowing one reused
/// [`Linter`] to serve requests across different roots while reusing the active root's corpus.
pub(crate) struct SdkCorpus<F: DiskCorpusFactory> {
    /// Factory constructing a disk corpus when the active root changes.
    open_disk: F,
    /// Currently bound disk corpus, switched lazily when a request targets a new root.
    active: Arc<RwLock<Option<ActiveDiskCorpus<F::Corpus>>>>,
}

impl<F: DiskCorpusFactory> SdkCorpus<F> {
    /// Creates an initially unbound switchable disk corpus backed by `open_disk`.
    #[must_use = "pass SdkCorpus into QueryPorts and CrossFileParts"]
    fn new(open_disk: F) -> Self {
        Self {
            open_disk,
            active: Arc::new(RwLock::new(None)),
        }
    }

    /// Ensures the active disk corpus is bound to `root`, rebuilding only when the root changes.
    fn bind_root(&self, root: RootPath) {
        {
            let guard = self.active.read().unwrap_or_else(PoisonError::into_inner);
            if let Some(current) = guard.as_ref()
                && current.root == root
            {
                return;
            }
        }
        let next = self.open_disk.create_corpus(root.clone());
        let mut guard = self.active.write().unwrap_or_else(PoisonError::into_inner);
        *guard = Some(ActiveDiskCorpus { root, corpus: next });
    }
}

impl<F: DiskCorpusFactory + Clone> Clone for SdkCorpus<F> {
    fn clone(&self) -> Self {
        Self {
            open_disk: self.open_disk.clone(),
            active: Arc::clone(&self.active),
        }
    }
}

impl<F: DiskCorpusFactory> fmt::Debug for SdkCorpus<F> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct(stringify!(SdkCorpus))
            .finish_non_exhaustive()
    }
}

impl<F: DiskCorpusFactory> CorpusPort for SdkCorpus<F> {
    fn inventory(&self, listing: CorpusListing) -> Result<CorpusInventory, CorpusError> {
        let guard = self.active.read().unwrap_or_else(PoisonError::into_inner);
        match guard.as_ref() {
            Some(current) => current.corpus.inventory(listing),
            None => Err(CorpusError::Unreadable {
                path: FilePath::from(String::new()),
                reason: ReadFailure::from(format!(
                    "{}: disk corpus root not bound",
                    stringify!(SdkCorpus)
                )),
            }),
        }
    }

    fn read(&self, entry: CorpusEntry<'_>) -> Result<FileVersion, CorpusError> {
        let guard = self.active.read().unwrap_or_else(PoisonError::into_inner);
        match guard.as_ref() {
            Some(current) => current.corpus.read(entry),
            None => Err(CorpusError::Unreadable {
                path: FilePath::from(String::new()),
                reason: ReadFailure::from(format!(
                    "{}: disk corpus root not bound",
                    stringify!(SdkCorpus)
                )),
            }),
        }
    }

    fn root(&self) -> RootState {
        let guard = self.active.read().unwrap_or_else(PoisonError::into_inner);
        match guard.as_ref() {
            Some(current) => current.corpus.root(),
            None => RootState::Unavailable(ReadFailure::from(format!(
                "{}: disk corpus root not bound",
                stringify!(SdkCorpus)
            ))),
        }
    }

    fn missing_contribution(&self, root: &OriginatingRoot, path: &FilePath) -> ReadFailure {
        let guard = self.active.read().unwrap_or_else(PoisonError::into_inner);
        match guard.as_ref() {
            Some(current) => current.corpus.missing_contribution(root, path),
            None => ReadFailure::from(format!("cannot read {}", path.as_ref())),
        }
    }

    fn stat(&self, path: &FilePath) -> Result<FileStat, CorpusError> {
        let guard = self.active.read().unwrap_or_else(PoisonError::into_inner);
        match guard.as_ref() {
            Some(current) => current.corpus.stat(path),
            None => Err(CorpusError::Unreadable {
                path: path.clone(),
                reason: ReadFailure::from(format!(
                    "disk corpus root not bound for {}",
                    path.as_ref()
                )),
            }),
        }
    }

    fn executable(&self, path: &FilePath) -> Result<FileExecutable, ReadFailure> {
        let guard = self.active.read().unwrap_or_else(PoisonError::into_inner);
        match guard.as_ref() {
            Some(current) => current.corpus.executable(path),
            None => Err(ReadFailure::from(format!(
                "disk corpus root not bound for {}",
                path.as_ref()
            ))),
        }
    }

    fn observe_entry(&self, path: &Path) -> ObservedEntryState {
        let guard = self.active.read().unwrap_or_else(PoisonError::into_inner);
        match guard.as_ref() {
            Some(current) => current.corpus.observe_entry(path),
            None => ObservedEntryState::Unknown,
        }
    }

    fn observed(&self, visit: impl FnMut(&Path, ObservedEntryState)) {
        let guard = self.active.read().unwrap_or_else(PoisonError::into_inner);
        if let Some(current) = guard.as_ref() {
            current.corpus.observed(visit);
        }
    }
}

impl<F: DiskCorpusFactory> MissingContribution for SdkCorpus<F> {
    fn missing_contribution(&self, root: &RootPath, path: &FilePath) -> ToolMessage {
        let originating = OriginatingRoot::from(root.clone());
        let failure = CorpusPort::missing_contribution(self, &originating, path);
        ToolMessage::from(String::from(failure))
    }
}

/// Ordered projection headings resolver backing `query::run` over the SDK's `CheckService` and
/// `LowerService`.
struct SdkHeadings<K: Instruments> {
    /// Front query checker.
    check: CheckService<SdkCheckEnv<K>>,
    /// Plan lowering and typing judge.
    lower: LowerService<SdkLowerEnv<K>>,
    /// Linked languages providing named relation declarations.
    language: LanguagePortService<K>,
}

impl<K: Instruments> fmt::Debug for SdkHeadings<K> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct(stringify!(SdkHeadings))
            .finish_non_exhaustive()
    }
}

impl<K: Instruments> SdkHeadings<K> {
    /// Builds a headings resolver over `check`, `lower`, and `language`.
    #[must_use = "pass SdkHeadings into RowsPorts"]
    const fn new(
        check: CheckService<SdkCheckEnv<K>>,
        lower: LowerService<SdkLowerEnv<K>>,
        language: LanguagePortService<K>,
    ) -> Self {
        Self {
            check,
            lower,
            language,
        }
    }

    /// Collects named relation declarations exposed by all linked languages.
    fn named_declarations(&self) -> Vec<NamedRelationSchema> {
        let mut declared = Vec::new();
        for connection in self.language.connections() {
            for rel in connection.walk().named_declarations() {
                let name = RelationName::from(String::from(<&str>::from(rel.name)));
                if declared
                    .iter()
                    .any(|existing: &NamedRelationSchema| existing.name == name)
                {
                    continue;
                }
                let columns: Vec<ShapeColumn> = rel
                    .columns
                    .iter()
                    .map(|col| ShapeColumn {
                        name: ColumnName::from(String::from(<&str>::from(col.name))),
                        kind: col.kind,
                    })
                    .collect();
                declared.push(NamedRelationSchema { name, columns });
            }
        }
        declared
    }

    /// Collects kind vocabularies across all linked languages.
    fn kind_vocabularies(&self) -> KindVocabularies {
        let mut vocab = Vec::new();
        for connection in self.language.connections() {
            let walk_vocab = connection.walk().vocabulary();
            let kinds: Vec<KindWord> = walk_vocab
                .kinds
                .0
                .iter()
                .map(|word| KindWord::from(String::from(<&str>::from(*word))))
                .collect();
            let fields: Vec<FieldWord> = walk_vocab
                .fields
                .0
                .iter()
                .map(|word| FieldWord::from(String::from(<&str>::from(*word))))
                .collect();
            let fixed: Vec<FixedName> = walk_vocab
                .fixed
                .0
                .iter()
                .map(|word| FixedName::from(String::from(<&str>::from(*word))))
                .collect();
            vocab.push(KindVocabulary {
                language: connection.name().clone(),
                kinds,
                fields,
                fixed,
            });
        }
        KindVocabularies(vocab)
    }
}

impl<K: Instruments> QueryHeadingsPort for SdkHeadings<K> {
    fn headings(&self, query: &RyoQlQuery) -> Result<Vec<Heading>, QueryHeadingsError> {
        let root_text: &str = query_root(query).into();
        if root_text.trim().is_empty() {
            return Err(QueryHeadingsError::BlankQuery);
        }
        let checked = self
            .check
            .check(RyoQlCheckRequest {
                text: query.clone(),
                hosted: Vec::new(),
                observations: Vec::new(),
                named: self.named_declarations(),
            })
            .map_err(|err| QueryHeadingsError::Refused {
                reason: Message::from(err.to_string()),
            })?;
        let vocab = self.kind_vocabularies();
        let judged = self
            .lower
            .judge(&checked, &vocab)
            .map_err(|err| match err {
                PlanError::Refused(check_err) => QueryHeadingsError::Refused {
                    reason: Message::from(check_err.to_string()),
                },
                other @ (PlanError::Admission { .. }
                | PlanError::MissingEmit
                | PlanError::UnknownKind(_)
                | PlanError::Unplanned(_)
                | PlanError::UnplannedPack(_)) => QueryHeadingsError::Refused {
                    reason: Message::from(other.to_string()),
                },
            })?;
        Ok(judged
            .headings
            .into_iter()
            .map(|col| Heading::from(col.as_ref()))
            .collect())
    }
}

/// Ordered key wrapper for grouping multi-root disk requests deterministically.
#[derive(Clone, Debug, PartialEq, Eq)]
struct OrderedRoot(RootPath);

impl Ord for OrderedRoot {
    fn cmp(&self, other: &Self) -> core::cmp::Ordering {
        self.0.as_ref().cmp(other.0.as_ref())
    }
}

impl PartialOrd for OrderedRoot {
    fn partial_cmp(&self, other: &Self) -> Option<core::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

/// One request paired with its original batch position.
struct IndexedSlot {
    /// Original index in the caller's batch.
    index: Count,
    /// Caller request.
    request: QueryRequest,
}

/// Root-switching wrapper around a `QueryUseCase` so one reused [`Linter`] can serve requests
/// across multiple repository roots while preserving exact request order.
#[derive(Debug)]
struct RootedQuery<U, F: DiskCorpusFactory> {
    /// Inner query use case.
    inner: U,
    /// Shared switchable disk corpus wired into `inner`.
    corpus: SdkCorpus<F>,
    /// Serializes root switches so concurrent calls on different roots never race.
    gate: Mutex<()>,
}

impl<U, F: DiskCorpusFactory> RootedQuery<U, F> {
    /// Wraps `inner` with its switchable `corpus`.
    #[must_use = "wrap RootedQuery in Measured before placing inside Linter"]
    const fn new(inner: U, corpus: SdkCorpus<F>) -> Self {
        Self {
            inner,
            corpus,
            gate: Mutex::new(()),
        }
    }
}

impl<U: QueryUseCase, F: DiskCorpusFactory> QueryUseCase for RootedQuery<U, F> {
    fn query(&self, requests: Vec<QueryRequest>) -> Vec<Result<QueryReport, QueryError>> {
        let mut distinct_roots: Vec<RootPath> = Vec::new();
        for request in &requests {
            if matches!(request.corpus, Corpus::Disk(_))
                && let Some(root_str) = request.root.to_str()
            {
                let candidate = RootPath::from(root_str.to_owned());
                if !distinct_roots.contains(&candidate) {
                    distinct_roots.push(candidate);
                }
            }
        }

        if distinct_roots.is_empty() {
            return self.inner.query(requests);
        }

        let _lock = self.gate.lock().unwrap_or_else(PoisonError::into_inner);
        if let [only_root] = distinct_roots.as_slice() {
            self.corpus.bind_root(only_root.clone());
            return self.inner.query(requests);
        }

        let total = requests.len();
        let mut by_root: BTreeMap<OrderedRoot, Vec<IndexedSlot>> = BTreeMap::new();
        let mut non_disk: Vec<IndexedSlot> = Vec::new();
        for (idx, request) in requests.into_iter().enumerate() {
            let slot = IndexedSlot {
                index: Count::from(idx),
                request,
            };
            if matches!(slot.request.corpus, Corpus::Disk(_))
                && let Some(root_str) = slot.request.root.to_str()
            {
                let key = OrderedRoot(RootPath::from(root_str.to_owned()));
                by_root.entry(key).or_default().push(slot);
            } else {
                non_disk.push(slot);
            }
        }

        let mut scattered: Vec<Option<Result<QueryReport, QueryError>>> =
            std::iter::repeat_with(|| None).take(total).collect();

        if !non_disk.is_empty() {
            let (indices, batch): (Vec<Count>, Vec<QueryRequest>) = non_disk
                .into_iter()
                .map(|slot| (slot.index, slot.request))
                .unzip();
            for (idx, answer) in indices.into_iter().zip(self.inner.query(batch)) {
                if let Some(cell) = scattered.get_mut(usize::from(idx)) {
                    *cell = Some(answer);
                }
            }
        }

        for (OrderedRoot(root), slots) in by_root {
            self.corpus.bind_root(root);
            let (indices, batch): (Vec<Count>, Vec<QueryRequest>) = slots
                .into_iter()
                .map(|slot| (slot.index, slot.request))
                .unzip();
            for (idx, answer) in indices.into_iter().zip(self.inner.query(batch)) {
                if let Some(cell) = scattered.get_mut(usize::from(idx)) {
                    *cell = Some(answer);
                }
            }
        }

        scattered.into_iter().flatten().collect()
    }
}

/// Translates `ValidateUseCase` answers into `ryo_query`'s [`RefusalPort`] span attributions.
#[derive(Debug)]
pub(crate) struct SdkRefusal<V> {
    /// Composed validator explaining refused rule queries.
    validator: V,
}

impl<V> SdkRefusal<V> {
    /// Wraps `validator` as a [`RefusalPort`].
    #[must_use = "pass SdkRefusal into QueryPorts or RowsPorts"]
    pub(crate) const fn new(validator: V) -> Self {
        Self { validator }
    }
}

impl<V: ValidateUseCase> RefusalPort for SdkRefusal<V> {
    fn refusal(&self, query: &RyoQlQuery, hosted: &[HostedRelation]) -> Refusal {
        let request = ValidateRequest {
            text: query.clone(),
            hosted: hosted.to_vec(),
            observations: Vec::new(),
            named: Vec::new(),
        };
        match self.validator.validate(request) {
            Ok(_) => Refusal::Unspanned,
            Err(ValidateError::Refused { error } | ValidateError::Uncompilable { error }) => {
                Refusal::Spanned(error)
            }
            Err(ValidateError::UnknownKind {
                reason,
                origin,
                span,
            }) => Refusal::Spanned(RefusedQuery {
                kind: RefusedKind::Invalid,
                message: reason,
                span,
                origin,
            }),
        }
    }
}

/// Builds disk corpus adapters combining every linked language's skipped directories with the
/// caller's cache store skip for each repository root, retaining one live `CorpusIgnoreAdapter`
/// per active root so `observe_entry` memoization and `observed` recording stay intact.
struct SdkDiskCorpusFactory<C, K, F, D> {
    /// Static directory names skipped by the registered languages.
    language_skips: Arc<[FilePath]>,
    /// Shared caller cache consulted for root-relative store directory skips.
    cache: SharedKeptRun<C>,
    /// Measuring kit forwarded to `ignore` corpus adapters.
    kit: K,
    /// Zero-sized builder constructing one concrete disk corpus adapter for a root.
    open_corpus: F,
    /// Marker tying the factory to its concrete disk corpus adapter type.
    corpus: PhantomData<D>,
}

impl<C, K: Clone, F: Clone, D> Clone for SdkDiskCorpusFactory<C, K, F, D> {
    fn clone(&self) -> Self {
        Self {
            language_skips: Arc::clone(&self.language_skips),
            cache: self.cache.clone(),
            kit: self.kit.clone(),
            open_corpus: self.open_corpus.clone(),
            corpus: PhantomData,
        }
    }
}

impl<C, K, F, D> DiskCorpusFactory for SdkDiskCorpusFactory<C, K, F, D>
where
    C: KeptRun,
    K: Instruments,
    F: Fn(RootPath, SkippedDirectories, K) -> D + Send + Sync,
    D: CorpusPort,
{
    type Corpus = D;

    fn create_corpus(&self, root: RootPath) -> Self::Corpus {
        let mut skipped = Vec::with_capacity(self.language_skips.len().saturating_add(1_usize));
        skipped.extend(self.language_skips.iter().cloned());
        skipped.extend(self.cache.skipped(&root).0);
        (self.open_corpus)(root, SkippedDirectories(skipped), self.kit.clone())
    }
}

/// Production builder opening one concrete `ignore` disk corpus adapter for `root`.
fn build_ignore_corpus<K>(root: RootPath, skipped: SkippedDirectories, kit: K) -> impl CorpusPort
where
    K: Instruments,
{
    ryo_query::outbound::corpus::factory::ignore(root, Vec::new(), skipped, kit)
}

/// No-op [`KeptRun`] wrapper used internally by `query::run`.
struct DiscardKeptRun<C>(C);

impl<C: CachePort> CachePort for DiscardKeptRun<C> {
    fn read(&self) -> Result<ryo_query::outbound::cache::types::Kept, ryo_query::CacheError> {
        self.0.read()
    }

    fn keep(
        &self,
        updates: &ryo_query::outbound::cache::types::Kept,
    ) -> Result<(), ryo_query::CacheError> {
        self.0.keep(updates)
    }
}

impl<C: CachePort> KeptRun for DiscardKeptRun<C> {
    fn skipped(&self, _root: &RootPath) -> SkippedDirectories {
        SkippedDirectories(Vec::new())
    }

    fn closed_workers(&self, workers: WorkerCount) -> WorkerCount {
        workers
    }
}

/// Static `QueryEnv` parameterized over kit `K`, budget `B`, scheduler `S`, closed-spread
/// scheduler `CS`, corpus factory `F`, load port `Ld`, globs port `Pg`, cache `C`, report `R`,
/// and refusal port `Rf`.
struct SdkQueryEnv<K, B, S, CS, F, Ld, Pg, C, R, Rf> {
    /// Measuring kit type marker.
    kit: PhantomData<K>,
    /// Cross-file budget type marker.
    budget: PhantomData<B>,
    /// Worker scheduler type marker.
    scheduler: PhantomData<S>,
    /// Closed cross-file scheduler type marker.
    closed_scheduler: PhantomData<CS>,
    /// Disk corpus factory type marker.
    corpus_factory: PhantomData<F>,
    /// Rule loader port type marker.
    load: PhantomData<Ld>,
    /// Path globs port type marker.
    path_globs: PhantomData<Pg>,
    /// Findings cache port type marker.
    cache: PhantomData<C>,
    /// Session report sink port type marker.
    report: PhantomData<R>,
    /// Refused-query attribution port type marker.
    refusal: PhantomData<Rf>,
}

impl<K, B, S, CS, F, Ld, Pg, C, R, Rf> ryo_query::inbound::use_cases::query::use_case::QueryEnv
    for SdkQueryEnv<K, B, S, CS, F, Ld, Pg, C, R, Rf>
where
    K: Instruments,
    B: RuleBudget,
    S: SchedulerPort,
    CS: SchedulerPort,
    F: DiskCorpusFactory,
    Ld: LoadPort,
    Pg: PathGlobsPort,
    C: CachePort,
    R: SessionReportPort,
    Rf: RefusalPort,
{
    type CrossFile = SdkCrossFileService<K, B, CS, SdkCorpus<F>>;
    type Scan = ScanService<SdkScanEnv<K>>;
    type Language = LanguagePortService<K>;
    type Load = Ld;
    type Corpus = SdkCorpus<F>;
    type PathGlobs = Pg;
    type Cache = C;
    type SessionReport = R;
    type Refusal = Rf;
    type Scheduler = S;
    type Instruments = K;
}

/// Static `RowsEnv` extending [`SdkQueryEnv`] with a concrete [`MemoryPort`] and [`SdkHeadings`].
struct SdkRowsEnv<K, B, S, CS, F, Ld, Pg, C, R, Rf, M> {
    /// Measuring kit type marker.
    kit: PhantomData<K>,
    /// Cross-file budget type marker.
    budget: PhantomData<B>,
    /// Worker scheduler type marker.
    scheduler: PhantomData<S>,
    /// Closed cross-file scheduler type marker.
    closed_scheduler: PhantomData<CS>,
    /// Disk corpus factory type marker.
    corpus_factory: PhantomData<F>,
    /// Rule loader port type marker.
    load: PhantomData<Ld>,
    /// Path globs port type marker.
    path_globs: PhantomData<Pg>,
    /// Findings cache port type marker.
    cache: PhantomData<C>,
    /// Session report sink port type marker.
    report: PhantomData<R>,
    /// Refused-query attribution port type marker.
    refusal: PhantomData<Rf>,
    /// Host memory probe port type marker.
    memory: PhantomData<M>,
}

impl<K, B, S, CS, F, Ld, Pg, C, R, Rf, M> ryo_query::inbound::use_cases::rows::use_case::RowsEnv
    for SdkRowsEnv<K, B, S, CS, F, Ld, Pg, C, R, Rf, M>
where
    K: Instruments,
    B: RuleBudget,
    S: SchedulerPort,
    CS: SchedulerPort,
    F: DiskCorpusFactory,
    Ld: LoadPort,
    Pg: PathGlobsPort,
    C: CachePort,
    R: SessionReportPort,
    Rf: RefusalPort,
    M: MemoryPort,
{
    type CrossFile = SdkCrossFileService<K, B, CS, SdkCorpus<F>>;
    type Scan = ScanService<SdkScanEnv<K>>;
    type Language = LanguagePortService<K>;
    type Load = Ld;
    type Corpus = SdkCorpus<F>;
    type PathGlobs = Pg;
    type Cache = C;
    type SessionReport = R;
    type Refusal = Rf;
    type Scheduler = S;
    type Memory = M;
    type Headings = SdkHeadings<K>;
    type Instruments = K;
}

/// All constructed collaborators wired together once by [`compose`].
pub(crate) struct ComposedParts<K, B, S, CS, F, Ld, Pg, C, R, Rf>
where
    K: Instruments,
    B: RuleBudget,
    S: SchedulerPort,
    CS: SchedulerPort,
    F: DiskCorpusFactory,
{
    /// Constructed per-file scan engine.
    scan: ScanService<SdkScanEnv<K>>,
    /// Constructed cross-file engine.
    cross_file: SdkCrossFileService<K, B, CS, SdkCorpus<F>>,
    /// Linked languages port for query execution.
    language: LanguagePortService<K>,
    /// Rule-group loader port.
    load: Ld,
    /// Switchable disk corpus port.
    corpus: SdkCorpus<F>,
    /// Path glob matcher port.
    path_globs: Pg,
    /// Cross-run findings cache port.
    cache: C,
    /// Session report sink port.
    session_report: R,
    /// Refused-query attribution port.
    refusal: Rf,
    /// Worker scheduler port.
    scheduler: S,
}

/// Supplied collaborators handed into the single private [`compose`] function.
pub(crate) struct QueryRunParts<K, B, S, CS, F, Ld, Pg, C, R, Rf>
where
    K: Instruments,
    F: DiskCorpusFactory,
{
    /// Registered language connections in ordinal order.
    linked: Vec<LanguageConnection>,
    /// Shared store factory.
    stores: SdkStores<K>,
    /// Switchable disk corpus shared with cross-file missing contribution lookups.
    corpus: SdkCorpus<F>,
    /// Cross-file rule budget guard (`UnboundedBudget` for `Linter`, `ResidentBudget` for `run`).
    budget: B,
    /// File-scan worker scheduler.
    scheduler: S,
    /// Closed cross-file spread scheduler.
    closed_scheduler: CS,
    /// Rule loader port.
    load: Ld,
    /// Path globs port.
    path_globs: Pg,
    /// Findings cache port.
    cache: C,
    /// Session report sink port.
    session_report: R,
    /// Refused-query attribution port.
    refusal: Rf,
    /// Measuring kit.
    kit: K,
}

/// Single composition function wiring the full scan and cross-file engine stack once from its
/// supplied connections and parts (shared by `Linter::new`, `Linter::instrumented`, and `query::run`).
pub(crate) fn compose<K, B, S, CS, F, Ld, Pg, C, R, Rf>(
    connections: QueryRunConnections,
    parts: QueryRunParts<K, B, S, CS, F, Ld, Pg, C, R, Rf>,
) -> ComposedParts<K, B, S, CS, F, Ld, Pg, C, R, Rf>
where
    K: Instruments,
    B: RuleBudget,
    S: SchedulerPort,
    CS: SchedulerPort,
    F: DiskCorpusFactory + Clone,
{
    let _: QueryRunConnections = connections;
    let kit = parts.kit;
    let compare = CompareService::new(kit.clone());
    let operators = OperatorCatalogService::new(kit.clone());
    let kernels = KernelsService::new(compare.clone(), kit.clone());
    let stops = StopsService::new(kit.clone());
    let run_service = RunService::new(kernels.clone(), stops, kit.clone());
    let prepare = PrepareService::new(kernels, kit.clone());
    let lower = LowerService::<SdkLowerEnv<K>>::new(LowerParts {
        compare: compare.clone(),
        catalog: CatalogService,
        description: DescriptionService,
        terms: TermsService,
        operators: operators.clone(),
        passes: PassesService::new(kit.clone()),
        partition: PartitionService::new(kit.clone()),
        instruments: kit.clone(),
    });
    let bind = BindService::<SdkBindEnv<K>>::new(lower, prepare, CatalogService, kit.clone());
    let screen = ScreenService::<SdkScreenEnv<K>>::new(ScreenParts {
        price: PriceService::new(kit.clone()),
        clauses: ClausesService::new(kit.clone()),
        witness_run: WitnessRunService::new(kit.clone()),
        compare: compare.clone(),
        catalog: CatalogService,
        description: DescriptionService,
        operators: operators.clone(),
        instruments: kit.clone(),
    });
    let prepare_screens = ScreenService::<SdkScreenEnv<K>>::new(ScreenParts {
        price: PriceService::new(kit.clone()),
        clauses: ClausesService::new(kit.clone()),
        witness_run: WitnessRunService::new(kit.clone()),
        compare,
        catalog: CatalogService,
        description: DescriptionService,
        operators: operators.clone(),
        instruments: kit.clone(),
    });
    let pass = ScreeningPassService::<SdkPassEnv<K>>::new(screen, SymbolTableService, kit.clone());
    let locate = LocateService::new(kit.clone());
    let openers = RegisteredOpeners::new(parts.linked.clone());
    let scan = ScanService::<SdkScanEnv<K>>::new(ScanParts {
        pass,
        run: run_service.clone(),
        stores: parts.stores.clone(),
        bind,
        prepare_screens,
        locate: locate.clone(),
        catalog: CatalogService,
        terms: TermsService,
        operators: operators.clone(),
        symbols: SymbolTableService,
        openers,
        instruments: kit.clone(),
    });
    let language_cross = LanguagePortService::new(Languages(parts.linked.clone()), kit.clone());
    let language_query = LanguagePortService::new(Languages(parts.linked), kit.clone());
    let cross_file =
        CrossFileService::<SdkCrossFileEnv<K, B, CS, SdkCorpus<F>>>::new(CrossFileParts {
            language: language_cross,
            stores: parts.stores,
            catalog: CatalogService,
            description: DescriptionService,
            operators,
            symbols: SymbolTableService,
            run: run_service,
            locate,
            spread: SchedulerCrossFileSpread::new(parts.closed_scheduler, kit.clone()),
            budget: parts.budget,
            missing: parts.corpus.clone(),
            instruments: kit,
        });
    ComposedParts {
        scan,
        cross_file,
        language: language_query,
        load: parts.load,
        corpus: parts.corpus,
        path_globs: parts.path_globs,
        cache: parts.cache,
        session_report: parts.session_report,
        refusal: parts.refusal,
        scheduler: parts.scheduler,
    }
}

/// Shared loader port, refusal port, and language skip list returned by [`build_shared_ports`].
struct SharedPorts<L, V> {
    /// Rule-group loader port.
    load: L,
    /// Refused-query span attribution port.
    refusal: SdkRefusal<V>,
    /// Static directory names skipped by all registered languages.
    language_skips: Arc<[FilePath]>,
}

/// Builds the rule loader port, validator refusal port, and language skip list shared by `Linter`
/// and `query::run`.
fn build_shared_ports<K>(
    linked: &[LanguageConnection],
    kit: K,
) -> SharedPorts<impl LoadPort + use<K>, impl ValidateUseCase + use<K>>
where
    K: Instruments,
{
    let language_skips: Arc<[FilePath]> = Languages(linked.to_vec())
        .skipped()
        .into_keys()
        .map(|directory| FilePath::from(String::from(<&str>::from(directory))))
        .collect();
    let syntax = SyntaxService::<SdkSyntaxEnv<K>>::new(kit.clone());
    let parse = ParseService::new(syntax, kit.clone());
    let compare = CompareService::new(kit.clone());
    let operators = OperatorCatalogService::new(kit.clone());
    let kernels = KernelsService::new(compare.clone(), kit.clone());
    let prepare = PrepareService::new(kernels, kit.clone());
    let lower_load = LowerService::<SdkLowerEnv<K>>::new(LowerParts {
        compare: compare.clone(),
        catalog: CatalogService,
        description: DescriptionService,
        terms: TermsService,
        operators: operators.clone(),
        passes: PassesService::new(kit.clone()),
        partition: PartitionService::new(kit.clone()),
        instruments: kit.clone(),
    });
    let loader =
        LoadService::<SdkLoadEnv<K>>::new(parse, lower_load, prepare, TermsService, kit.clone());
    let load = ryo_query::outbound::load::factory::programs(loader, kit.clone());

    let check_syntax = SyntaxService::<SdkSyntaxEnv<K>>::new(kit.clone());
    let check_service = CheckService::<SdkCheckEnv<K>>::new(
        check_syntax,
        CatalogService,
        operators.clone(),
        kit.clone(),
    );
    let lower_validate = LowerService::<SdkLowerEnv<K>>::new(LowerParts {
        compare,
        catalog: CatalogService,
        description: DescriptionService,
        terms: TermsService,
        operators,
        passes: PassesService::new(kit.clone()),
        partition: PartitionService::new(kit.clone()),
        instruments: kit.clone(),
    });
    let validate_language = LanguagePortService::new(Languages(linked.to_vec()), kit.clone());
    let validator = ryo_validate::inbound::use_cases::validate::use_case::ValidateUseCaseImpl::<
        ryo_validate::inbound::use_cases::validate::use_case::ValidatePorts<_, _, _, K>,
    >::new(
        ryo_validate::outbound::check::factory::ryoql(check_service, kit.clone()),
        ryo_validate::outbound::judge::factory::plan(lower_validate, kit.clone()),
        validate_language,
        kit,
    );
    SharedPorts {
        load,
        refusal: SdkRefusal::new(validator),
        language_skips,
    }
}

/// Builds a full production [`Linter`] using silent instrumentation (`InstrumentsOff`) and the
/// silent session report sink.
pub(super) fn build_silent_linter<C, S>(
    connections: QueryRunConnections,
    languages: LanguageRegistrations<InstrumentsOff>,
    pool: WorkerPool<S>,
    cache: C,
) -> Linter
where
    C: KeptRun + 'static,
    S: SchedulerPort + 'static,
{
    build_linter(
        connections,
        languages,
        pool,
        cache,
        InstrumentsOff,
        ryo_query::outbound::session_report::factory::off(InstrumentsOff),
    )
}

/// Builds a full production [`Linter`] once, emitting `sdk.linter.new` around composition.
pub(super) fn build_linter<C, K, R, S>(
    connections: QueryRunConnections,
    languages: LanguageRegistrations<K>,
    pool: WorkerPool<S>,
    cache: C,
    kit: K,
    report: R,
) -> Linter
where
    C: KeptRun + 'static,
    K: Instruments,
    R: SessionReportPort + 'static,
    S: SchedulerPort + 'static,
{
    let start = kit.enter(PointName::from(SdkPoint::LinterNew));
    let linked = languages.into_registered();
    let shared = build_shared_ports(&linked, kit.clone());
    let shared_cache = SharedKeptRun::new(cache);
    let corpus = SdkCorpus::new(SdkDiskCorpusFactory {
        language_skips: shared.language_skips,
        cache: shared_cache.clone(),
        kit: kit.clone(),
        open_corpus: build_ignore_corpus::<K>,
        corpus: PhantomData,
    });
    let scheduler = SharedScheduler::from_arc(pool.scheduler);
    let host_cap = u32::from(connections.host_workers()).max(1_u32);
    let closed_workers = shared_cache.closed_workers(pool.workers);
    let effective_closed = u32::from(closed_workers).min(host_cap);
    let closed_scheduler = if effective_closed <= 1_u32 {
        ClosedSpreadScheduler::Single(ryo_query::outbound::scheduler::factory::sequential(
            kit.clone(),
        ))
    } else {
        ClosedSpreadScheduler::Pooled(scheduler.clone())
    };
    let stores = Stores::new(ColumnPoolService::new(kit.clone()), kit.clone());
    let parts = compose(
        connections,
        QueryRunParts {
            linked,
            stores,
            corpus: corpus.clone(),
            budget: UnboundedBudget::new(kit.clone()),
            scheduler,
            closed_scheduler,
            load: shared.load,
            path_globs: ryo_query::outbound::path_globs::factory::globset(kit.clone()),
            cache: shared_cache,
            session_report: report,
            refusal: shared.refusal,
            kit: kit.clone(),
        },
    );
    let use_case = ryo_query::inbound::use_cases::query::use_case::QueryUseCaseImpl::<
        SdkQueryEnv<_, _, _, _, _, _, _, _, _, _>,
    >::new(
        ryo_query::inbound::use_cases::query::use_case::QueryPorts {
            scan: parts.scan,
            cross_file: parts.cross_file,
            language: parts.language,
            load: parts.load,
            corpus: parts.corpus,
            path_globs: parts.path_globs,
            cache: parts.cache,
            session_report: parts.session_report,
            refusal: parts.refusal,
            scheduler: parts.scheduler,
        },
        kit.clone(),
    );
    let rooted = RootedQuery::new(use_case, corpus);
    kit.leave(start, &[]);
    let measured = Measured { inner: rooted, kit };
    Linter {
        inner: Box::new(measured),
    }
}

/// Composes `RowsUseCaseImpl` once for a single `query::run` call with `ResidentBudget` and
/// executes `request`.
pub(super) fn build_and_run_rows<S>(
    connections: QueryRunConnections,
    languages: LanguageRegistrations<InstrumentsOff>,
    pool: &WorkerPool<S>,
    memory: MemoryBudget,
    request: RunRequest,
) -> Result<RunReport, RowsError>
where
    S: SchedulerPort + 'static,
{
    let kit = InstrumentsOff;
    let linked = languages.into_registered();
    let shared = build_shared_ports(&linked, kit);
    let cache = SharedKeptRun::new(DiscardKeptRun(
        ryo_query::outbound::cache::factory::discard(kit),
    ));
    let corpus = SdkCorpus::new(SdkDiskCorpusFactory {
        language_skips: shared.language_skips,
        cache: cache.clone(),
        kit,
        open_corpus: build_ignore_corpus::<InstrumentsOff>,
        corpus: PhantomData,
    });
    if let Some(root_str) = request.root.to_str() {
        corpus.bind_root(RootPath::from(root_str.to_owned()));
    }
    let memory_port = ryo_query::outbound::memory::factory::sysinfo(memory, kit);
    let captured_budget = match memory_port.budget() {
        Ok(bytes) => bytes,
        Err(_) => MemoryBytes::from(u64::MAX),
    };
    let resident_budget = ResidentBudget::new(
        ryo_query::outbound::memory::factory::sysinfo(memory, kit),
        captured_budget,
        kit,
    );

    let headings_syntax = SyntaxService::<SdkSyntaxEnv<InstrumentsOff>>::new(kit);
    let headings_operators = OperatorCatalogService::new(kit);
    let headings_check = CheckService::<SdkCheckEnv<InstrumentsOff>>::new(
        headings_syntax,
        CatalogService,
        headings_operators.clone(),
        kit,
    );
    let headings_lower = LowerService::<SdkLowerEnv<InstrumentsOff>>::new(LowerParts {
        compare: CompareService::new(kit),
        catalog: CatalogService,
        description: DescriptionService,
        terms: TermsService,
        operators: headings_operators,
        passes: PassesService::new(kit),
        partition: PartitionService::new(kit),
        instruments: kit,
    });
    let headings_language = LanguagePortService::new(Languages(linked.clone()), kit);
    let headings = SdkHeadings::new(headings_check, headings_lower, headings_language);

    let scheduler = SharedScheduler::from_arc(Arc::clone(&pool.scheduler));
    let host_cap = u32::from(connections.host_workers()).max(1_u32);
    let effective_closed = u32::from(pool.workers).min(host_cap);
    let closed_scheduler = if effective_closed <= 1_u32 {
        ClosedSpreadScheduler::Single(ryo_query::outbound::scheduler::factory::sequential(kit))
    } else {
        ClosedSpreadScheduler::Pooled(scheduler.clone())
    };
    let stores = Stores::new(ColumnPoolService::new(kit), kit);
    let parts = compose(
        connections,
        QueryRunParts {
            linked,
            stores,
            corpus,
            budget: resident_budget,
            scheduler,
            closed_scheduler,
            load: shared.load,
            path_globs: ryo_query::outbound::path_globs::factory::globset(kit),
            cache,
            session_report: ryo_query::outbound::session_report::factory::off(kit),
            refusal: shared.refusal,
            kit,
        },
    );
    let rows = ryo_query::inbound::use_cases::rows::use_case::RowsUseCaseImpl::<
        SdkRowsEnv<_, _, _, _, _, _, _, _, _, _, _>,
    >::new(
        ryo_query::inbound::use_cases::rows::use_case::RowsPorts {
            scan: parts.scan,
            cross_file: parts.cross_file,
            language: parts.language,
            load: parts.load,
            corpus: parts.corpus,
            path_globs: parts.path_globs,
            cache: parts.cache,
            session_report: parts.session_report,
            refusal: parts.refusal,
            scheduler: parts.scheduler,
            memory: memory_port,
            headings,
        },
        kit,
    );
    rows.rows(request)
}
