//! Single production composition root wiring `Linter::new`, `Linter::instrumented`, `query::run`,
//! and `query::run_instrumented` with once-built shared services and zero-erasure static wiring.

use super::connections::{QueryRunConnections, SequentialScheduler};
use super::corpus::{
    RootEntry, RootedQuery, RoundDiskCorpus, SdkDiskCorpusFactory, SdkMissingContribution,
    build_ignore_corpus, canonical_root_key,
};
use super::headings::{
    FixedBudgetMemory, SdkHeadings, SdkRefusal, SharedMemory, collect_named_declarations,
};
use super::openers::RegisteredOpeners;
use super::pool::PoolScheduler;
use super::types::{Linter, WorkerPool};
use crate::domain::cache::types::{KeptRun, SharedKeptRun};
use crate::domain::capacity::types::ClosedSpreadScheduler;
use crate::domain::language::types::LanguageRegistrations;
use crate::domain::wiring::types::{
    Measured, SdkCheckEnv, SdkLowerEnv, SdkPoint, SdkSyntaxEnv, SharedCheck, SharedLower,
    SharedSyntax,
};
use crate::resources::query::cache::composition::build_off_with;
use core::marker::PhantomData;
use instrumentation::{Instruments, Off as InstrumentsOff, PointName};
use ryo_engine::{
    ClausesService, ClosedPopulations, CrossFile, CrossFileAnswers, CrossFileEnv, CrossFileError,
    CrossFileParts, CrossFileRun, CrossFileService, CrossFileSink, FileAnswers, Handover,
    Handovers, JobRules, MissingContribution, PriceService, ProjectInputs, ProjectPopulation,
    RuleBudget, Scan, ScanEnv, ScanFile, ScanInputs, ScanParts, ScanResult, ScanService,
    ScanWorkers, Screen, ScreenEnv, ScreenFile, ScreenParts, ScreenRequirements, ScreenScratch,
    ScreenService, ScreenTarget, ScreeningPassEnv, ScreeningPassService, Screens, UnboundedBudget,
    Verdict, WitnessRunService, WorkerFile,
};
use ryo_language::{
    FilePath, FileProject, GivenProjectInventory, Intern, LanguageConnection, LanguageError,
    LanguagePort, LanguagePortService, Languages, LinkedNames, ManifestReading, ProjectAnswer,
    ProjectEntries, ProjectToRead, RootPath, SymbolTableService, Symbols, TypedReader,
    UnknownReasons,
};
use ryo_operators::{
    CompareService, KernelsService, OperatorCatalogService, PrepareService, RuleOrdinal,
    RunService, StopsService,
};
use ryo_plan::lower::service::LowerParts;
use ryo_plan::partition::service::PartitionService;
use ryo_plan::passes::service::PassesService;
use ryo_plan::{BindingNumber, LowerService};
use ryo_programs::bind::service::BindEnv;
use ryo_programs::load::service::LoadEnv;
use ryo_programs::{BindService, BoundPrograms, LoadService, LoadedRules, Programs};
use ryo_query::inbound::use_cases::rows::interface::RowsUseCase as _;
use ryo_query::outbound::load::types::LoadGroups;
use ryo_query::outbound::path_globs::types::{Glob, GlobPathOrdinal, SortedPaths};
use ryo_query::{
    CachePort, CorpusPort, LoadPort, MemoryBudget, MemoryPort, PathGlobsError, PathGlobsPort, Port,
    ReadFailure, Refusal, RefusalPort, RequestHosts, ResidentBudget, RoundTally, RowsError,
    RunReport, RunRequest, SchedulerCrossFileSpread, SchedulerPort, SessionReportPort, WorkerCount,
};
use ryo_relations::{
    CatalogService, DescriptionService, HostedRelation, KindVocabularies, RowWriter, TermsService,
};
use ryo_ryoql::{CheckService, ParseService, RyoQlQuery, SyntaxService};
use ryo_store::{ColumnPoolService, PackedTable, Store, Stores};
use ryo_table::{PackTables, WorkerShare};
use ryo_tree::LocateService;
use ryo_validate::inbound::use_cases::validate::interface::ValidateUseCase;
use std::sync::Arc;

/// Concrete SDK store factory backed by `ryo_store`.
pub(super) type SdkStores<K> = Stores<ColumnPoolService<K>, K>;

/// Concrete worker store type yielded by [`SdkStores`].
pub(super) type SdkWorkerStore<K> = Store<ColumnPoolService<K>, K>;

/// Concrete project population type shared by `ScanService` and `CrossFileService`.
pub(super) type SdkProjectPopulation<K> = ProjectPopulation<PackedTable, K, SymbolTableService>;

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
    type Parse = ParseService<SharedSyntax<SyntaxService<SdkSyntaxEnv<K>>>, K>;
    type Lower = SharedLower<LowerService<SdkLowerEnv<K>>>;
    type Prepare = SdkPrepare<K>;
    type Terms = TermsService;
    type Instruments = K;
}

/// Static [`BindEnv`] binding lowering, preparation, relation catalog, and kit `K`.
#[derive(Debug)]
pub(super) struct SdkBindEnv<K>(PhantomData<K>);

impl<K: Instruments> BindEnv for SdkBindEnv<K> {
    type Lower = SharedLower<LowerService<SdkLowerEnv<K>>>;
    type Prepare = SdkPrepare<K>;
    type Catalog = CatalogService;
    type Instruments = K;
}

/// Static zero-erasure `Arc` wrapper sharing one constructed [`Screen`] service across
/// `ScreeningPassService` and `ScanService::prepare_screens`.
#[derive(Debug)]
pub(super) struct SharedScreen<T>(Arc<T>);

impl<T> Clone for SharedScreen<T> {
    fn clone(&self) -> Self {
        Self(Arc::clone(&self.0))
    }
}

impl<T: Screen> Screen for SharedScreen<T> {
    fn prepare_screens(
        &self,
        programs: &Programs,
        requirements: &ScreenRequirements,
        bound: &BoundPrograms,
        admitted: &[RuleOrdinal],
        target: ScreenTarget<'_>,
        words: &mut impl Intern,
    ) -> Screens {
        self.0
            .prepare_screens(programs, requirements, bound, admitted, target, words)
    }

    fn contents<F>(
        &self,
        screens: &Screens,
        bindings: &[BindingNumber],
        file: &F,
        scratch: &mut ScreenScratch,
        verdicts: &mut [Verdict],
    ) where
        F: ScreenFile,
    {
        self.0.contents(screens, bindings, file, scratch, verdicts);
    }

    fn checks<F>(
        &self,
        screens: &Screens,
        bindings: &[BindingNumber],
        file: &F,
        scratch: &mut ScreenScratch,
        verdicts: &mut [Verdict],
    ) where
        F: ScreenFile,
    {
        self.0.checks(screens, bindings, file, scratch, verdicts);
    }
}

/// Static [`ScreenEnv`] binding pricing, clauses, witness checks, and static catalogs.
#[derive(Debug)]
pub(super) struct SdkScreenEnv<K>(PhantomData<K>);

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

/// Static [`ScreeningPassEnv`] binding the shared screen service, symbol table, and kit `K`.
#[derive(Debug)]
pub(super) struct SdkPassEnv<K>(PhantomData<K>);

impl<K: Instruments> ScreeningPassEnv for SdkPassEnv<K> {
    type Screen = SharedScreen<ScreenService<SdkScreenEnv<K>>>;
    type Symbols = SymbolTableService;
    type Instruments = K;
}

/// Static [`ScanEnv`] binding all scan collaborators, stores, and per-worker language openers.
#[derive(Debug)]
pub(super) struct SdkScanEnv<K>(PhantomData<K>);

impl<K: Instruments> ScanEnv for SdkScanEnv<K> {
    type Host = RequestHosts;
    type Project = SdkProjectPopulation<K>;
    type Stores = SdkStores<K>;
    type Locate = LocateService<K>;
    type Openers = RegisteredOpeners;
    type ScreeningPass = ScreeningPassService<SdkPassEnv<K>>;
    type Run = SdkRun<K>;
    type Bind = BindService<SdkBindEnv<K>>;
    type PrepareScreens = SharedScreen<ScreenService<SdkScreenEnv<K>>>;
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
    type Language = SharedLanguage<LanguagePortService<K>>;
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

/// Static zero-erasure `Arc` forwarding wrapper for [`Scan`].
#[derive(Debug)]
struct SharedScan<T>(Arc<T>);

impl<T> Clone for SharedScan<T> {
    fn clone(&self) -> Self {
        Self(Arc::clone(&self.0))
    }
}

impl<T: ScanWorkers> ScanWorkers for SharedScan<T> {
    type Locate = T::Locate;
    type Store = T::Store;
    type Host = T::Host;
    type Project = T::Project;
    type Shared<'p>
        = T::Shared<'p>
    where
        Self::Host: 'p;
    type Scratch<'s>
        = T::Scratch<'s>
    where
        Self: 's;

    fn share<'p>(&self, inputs: ScanInputs<'p, Self::Host>) -> Self::Shared<'p>
    where
        Self::Host: 'p,
    {
        self.0.share(inputs)
    }

    fn open<'s, 'p>(
        &'s self,
        shared: &'s Self::Shared<'p>,
        share: WorkerShare,
        rules: JobRules<'s>,
    ) -> Self::Scratch<'s>
    where
        Self::Host: 'p,
    {
        self.0.open(shared, share, rules)
    }
}

impl<T: Scan> Scan for SharedScan<T> {
    fn scan<'s, X, O>(
        &'s self,
        file: ScanFile<'_, Self::Project, O>,
        scratch: &mut Self::Scratch<'s>,
        findings: &mut FileAnswers<Self::Store>,
        cross_file: &mut X,
    ) -> ScanResult
    where
        X: CrossFileSink<Self::Store>,
        O: FileProject,
    {
        self.0.scan(file, scratch, findings, cross_file)
    }

    fn visit_file<O, R>(
        &self,
        file: WorkerFile<'_, '_, Self::Store, Self::Locate, Self::Host, Self::Project, O>,
        reader: &mut R,
    ) -> ScanResult
    where
        O: FileProject,
        R: TypedReader,
    {
        self.0.visit_file(file, reader)
    }
}

/// Static zero-erasure `Arc` forwarding wrapper for [`CrossFile`].
#[derive(Debug)]
struct SharedCrossFile<T>(Arc<T>);

impl<T> Clone for SharedCrossFile<T> {
    fn clone(&self) -> Self {
        Self(Arc::clone(&self.0))
    }
}

impl<T: CrossFile> CrossFile for SharedCrossFile<T> {
    type Store = T::Store;
    type Host = T::Host;
    type Instruments = T::Instruments;
    type Symbols = T::Symbols;

    fn project_population<O>(
        &self,
        programs: &Programs,
        selected: &[RuleOrdinal],
        inputs: ProjectInputs<'_, O>,
    ) -> ProjectPopulation<<Self::Store as PackTables>::Packed, Self::Instruments, Self::Symbols>
    where
        O: FileProject,
    {
        self.0.project_population(programs, selected, inputs)
    }

    fn receive(&self, handover: &mut Handover<Self::Store>) {
        self.0.receive(handover);
    }

    fn cross_file<O>(
        &self,
        run: CrossFileRun<'_, Self::Host, O>,
        handed: Handovers<Self::Store>,
        retained: &mut ClosedPopulations<<Self::Store as PackTables>::Packed>,
    ) -> Result<CrossFileAnswers<Self::Store>, CrossFileError>
    where
        O: FileProject,
    {
        self.0.cross_file(run, handed, retained)
    }
}

/// Static zero-erasure `Arc` forwarding wrapper for [`LanguagePort`].
#[derive(Debug)]
struct SharedLanguage<T>(Arc<T>);

impl<T> Clone for SharedLanguage<T> {
    fn clone(&self) -> Self {
        Self(Arc::clone(&self.0))
    }
}

impl<T: LanguagePort> LanguagePort for SharedLanguage<T> {
    fn connections(&self) -> &[LanguageConnection] {
        self.0.connections()
    }

    fn kind_vocabularies(&self) -> KindVocabularies {
        self.0.kind_vocabularies()
    }

    fn linked(&self) -> LinkedNames {
        self.0.linked()
    }

    fn project(
        &self,
        project: &ProjectToRead<'_>,
        symbols: &mut Symbols,
        // ignore: idiomatic.arch/no-dyn-trait - LanguagePort contract boundary
        rows: &mut dyn RowWriter,
    ) -> Result<ProjectAnswer, LanguageError> {
        self.0.project(project, symbols, rows)
    }

    fn project_entries(&self, project: &ProjectToRead<'_>) -> ProjectEntries {
        self.0.project_entries(project)
    }

    fn reads_manifest(&self, path: &FilePath) -> ManifestReading {
        self.0.reads_manifest(path)
    }

    fn unknown_reasons(&self) -> UnknownReasons {
        self.0.unknown_reasons()
    }
}

/// Static zero-erasure `Arc` forwarding wrapper for [`LoadPort`].
#[derive(Debug)]
struct SharedLoad<T>(Arc<T>);

impl<T> Clone for SharedLoad<T> {
    fn clone(&self) -> Self {
        Self(Arc::clone(&self.0))
    }
}

impl<T: LoadPort> LoadPort for SharedLoad<T> {
    fn load(&self, groups: LoadGroups<'_>) -> Vec<LoadedRules> {
        self.0.load(groups)
    }
}

/// Static zero-erasure `Arc` forwarding wrapper for [`PathGlobsPort`].
#[derive(Debug)]
struct SharedPathGlobs<T>(Arc<T>);

impl<T> Clone for SharedPathGlobs<T> {
    fn clone(&self) -> Self {
        Self(Arc::clone(&self.0))
    }
}

impl<T: PathGlobsPort> PathGlobsPort for SharedPathGlobs<T> {
    type Compiled = T::Compiled;

    fn compile(&self, globs: &[Glob]) -> Result<Self::Compiled, PathGlobsError> {
        self.0.compile(globs)
    }

    fn parse(&self, glob: &Glob) -> Result<(), PathGlobsError> {
        self.0.parse(glob)
    }

    fn select(
        &self,
        paths: &SortedPaths,
        includes: &[&Self::Compiled],
        exclude: &Self::Compiled,
        out: &mut Vec<GlobPathOrdinal>,
    ) {
        self.0.select(paths, includes, exclude, out);
    }
}

/// Static zero-erasure `Arc` forwarding wrapper for [`SessionReportPort`].
#[derive(Debug)]
struct SharedSessionReport<T>(Arc<T>);

impl<T> Clone for SharedSessionReport<T> {
    fn clone(&self) -> Self {
        Self(Arc::clone(&self.0))
    }
}

impl<T: SessionReportPort> SessionReportPort for SharedSessionReport<T> {
    fn round(&self, tally: &RoundTally) {
        self.0.round(tally);
    }
}

/// Static zero-erasure `Arc` forwarding wrapper for [`RefusalPort`].
#[derive(Debug)]
struct SharedRefusal<T>(Arc<T>);

impl<T> Clone for SharedRefusal<T> {
    fn clone(&self) -> Self {
        Self(Arc::clone(&self.0))
    }
}

impl<T: RefusalPort> RefusalPort for SharedRefusal<T> {
    fn refusal(&self, query: &RyoQlQuery, hosted: &[HostedRelation]) -> Refusal {
        self.0.refusal(query, hosted)
    }
}

/// Static `QueryEnv` over shared once-built engine services and a per-root or memory corpus.
struct SdkQueryEnv<K, B, S, CS, Co, M, Ld, Pg, C, R, Rf> {
    /// Measuring kit type marker.
    kit: PhantomData<K>,
    /// Rule budget type marker.
    budget: PhantomData<B>,
    /// Worker scheduler type marker.
    scheduler: PhantomData<S>,
    /// Closed cross-file scheduler type marker.
    closed_scheduler: PhantomData<CS>,
    /// Corpus port type marker.
    corpus: PhantomData<Co>,
    /// Missing-contribution resolver type marker.
    missing: PhantomData<M>,
    /// Rule loader port type marker.
    load: PhantomData<Ld>,
    /// Path globs port type marker.
    path_globs: PhantomData<Pg>,
    /// Cache port type marker.
    cache: PhantomData<C>,
    /// Session report sink type marker.
    report: PhantomData<R>,
    /// Refusal port type marker.
    refusal: PhantomData<Rf>,
}

impl<K, B, S, CS, Co, M, Ld, Pg, C, R, Rf> ryo_query::inbound::use_cases::query::use_case::QueryEnv
    for SdkQueryEnv<K, B, S, CS, Co, M, Ld, Pg, C, R, Rf>
where
    K: Instruments,
    B: RuleBudget,
    S: SchedulerPort,
    CS: SchedulerPort,
    Co: CorpusPort,
    M: MissingContribution,
    Ld: LoadPort,
    Pg: PathGlobsPort,
    C: CachePort,
    R: SessionReportPort,
    Rf: RefusalPort,
{
    type CrossFile = SharedCrossFile<SdkCrossFileService<K, B, CS, M>>;
    type Scan = SharedScan<ScanService<SdkScanEnv<K>>>;
    type Language = SharedLanguage<LanguagePortService<K>>;
    type Load = SharedLoad<Ld>;
    type Corpus = Co;
    type PathGlobs = SharedPathGlobs<Pg>;
    type Cache = C;
    type SessionReport = SharedSessionReport<R>;
    type Refusal = SharedRefusal<Rf>;
    type Scheduler = S;
    type Instruments = K;
}

/// Static `RowsEnv` extending the shared services with a concrete [`MemoryPort`] and
/// [`SdkHeadings`].
struct SdkRowsEnv<K, B, S, CS, Co, M, Ld, Pg, C, R, Rf, Mem> {
    /// Measuring kit type marker.
    kit: PhantomData<K>,
    /// Rule budget type marker.
    budget: PhantomData<B>,
    /// Worker scheduler type marker.
    scheduler: PhantomData<S>,
    /// Closed cross-file scheduler type marker.
    closed_scheduler: PhantomData<CS>,
    /// Corpus port type marker.
    corpus: PhantomData<Co>,
    /// Missing-contribution resolver type marker.
    missing: PhantomData<M>,
    /// Rule loader port type marker.
    load: PhantomData<Ld>,
    /// Path globs port type marker.
    path_globs: PhantomData<Pg>,
    /// Cache port type marker.
    cache: PhantomData<C>,
    /// Session report sink type marker.
    report: PhantomData<R>,
    /// Refusal port type marker.
    refusal: PhantomData<Rf>,
    /// Host memory probe port type marker.
    memory: PhantomData<Mem>,
}

impl<K, B, S, CS, Co, M, Ld, Pg, C, R, Rf, Mem>
    ryo_query::inbound::use_cases::rows::use_case::RowsEnv
    for SdkRowsEnv<K, B, S, CS, Co, M, Ld, Pg, C, R, Rf, Mem>
where
    K: Instruments,
    B: RuleBudget,
    S: SchedulerPort,
    CS: SchedulerPort,
    Co: CorpusPort,
    M: MissingContribution,
    Ld: LoadPort,
    Pg: PathGlobsPort,
    C: CachePort,
    R: SessionReportPort,
    Rf: RefusalPort,
    Mem: MemoryPort,
{
    type CrossFile = SharedCrossFile<SdkCrossFileService<K, B, CS, M>>;
    type Scan = SharedScan<ScanService<SdkScanEnv<K>>>;
    type Language = SharedLanguage<LanguagePortService<K>>;
    type Load = SharedLoad<Ld>;
    type Corpus = Co;
    type PathGlobs = SharedPathGlobs<Pg>;
    type Cache = C;
    type SessionReport = SharedSessionReport<R>;
    type Refusal = SharedRefusal<Rf>;
    type Scheduler = S;
    type Memory = Mem;
    type Headings = SdkHeadings<K>;
    type Instruments = K;
}

/// Kernel services built once per composition and shared via `Arc` into scan, cross-file, loader,
/// validator, and headings collaborators without duplicate construction.
struct KernelServices<K: Instruments> {
    /// Shared syntax parser service.
    syntax: SharedSyntax<SyntaxService<SdkSyntaxEnv<K>>>,
    /// Comparison kernel service.
    compare: CompareService<K>,
    /// Operator catalog service.
    operators: OperatorCatalogService<K>,
    /// Kernel preparation service.
    prepare: SdkPrepare<K>,
    /// Operator graph runner service.
    run: SdkRun<K>,
    /// Shared plan lowering and typing service.
    lower: SharedLower<LowerService<SdkLowerEnv<K>>>,
    /// Shared front RyoQL check service.
    check: SharedCheck<CheckService<SdkCheckEnv<K>>>,
}

/// Builds every kernel service once for `kit`.
fn build_kernel_services<K>(kit: &K) -> KernelServices<K>
where
    K: Instruments,
{
    let syntax = SharedSyntax(Arc::new(SyntaxService::<SdkSyntaxEnv<K>>::new(kit.clone())));
    let compare = CompareService::new(kit.clone());
    let operators = OperatorCatalogService::new(kit.clone());
    let kernels = KernelsService::new(compare.clone(), kit.clone());
    let stops = StopsService::new(kit.clone());
    let run = RunService::new(kernels.clone(), stops, kit.clone());
    let prepare = PrepareService::new(kernels, kit.clone());
    let lower = SharedLower(Arc::new(LowerService::<SdkLowerEnv<K>>::new(LowerParts {
        compare: compare.clone(),
        catalog: CatalogService,
        description: DescriptionService,
        terms: TermsService,
        operators: operators.clone(),
        passes: PassesService::new(kit.clone()),
        partition: PartitionService::new(kit.clone()),
        instruments: kit.clone(),
    })));
    let check = SharedCheck(Arc::new(CheckService::<SdkCheckEnv<K>>::new(
        syntax.clone(),
        CatalogService,
        operators.clone(),
        kit.clone(),
    )));
    KernelServices {
        syntax,
        compare,
        operators,
        prepare,
        run,
        lower,
        check,
    }
}

/// All constructed collaborators wired together once by [`compose`].
pub(crate) struct ComposedParts<K, B, S, CS, M, Ld, Pg, C, R, Rf>
where
    K: Instruments,
    B: RuleBudget,
    S: SchedulerPort,
    CS: SchedulerPort,
    M: MissingContribution,
{
    /// Constructed per-file scan engine.
    scan: SharedScan<ScanService<SdkScanEnv<K>>>,
    /// Constructed cross-file engine.
    cross_file: SharedCrossFile<SdkCrossFileService<K, B, CS, M>>,
    /// Linked languages port shared across query and cross-file execution.
    language: SharedLanguage<LanguagePortService<K>>,
    /// Rule-group loader port.
    load: SharedLoad<Ld>,
    /// Path glob matcher port.
    path_globs: SharedPathGlobs<Pg>,
    /// Cross-run findings cache port.
    cache: C,
    /// Session report sink port.
    session_report: SharedSessionReport<R>,
    /// Refused-query attribution port.
    refusal: SharedRefusal<Rf>,
    /// Worker scheduler port.
    scheduler: S,
    /// Measuring kit.
    kit: K,
}

impl<K, B, S, CS, M, Ld, Pg, C, R, Rf> Clone for ComposedParts<K, B, S, CS, M, Ld, Pg, C, R, Rf>
where
    K: Instruments,
    B: RuleBudget,
    S: SchedulerPort + Clone,
    CS: SchedulerPort,
    M: MissingContribution,
    C: Clone,
{
    fn clone(&self) -> Self {
        Self {
            scan: self.scan.clone(),
            cross_file: self.cross_file.clone(),
            language: self.language.clone(),
            load: self.load.clone(),
            path_globs: self.path_globs.clone(),
            cache: self.cache.clone(),
            session_report: self.session_report.clone(),
            refusal: self.refusal.clone(),
            scheduler: self.scheduler.clone(),
            kit: self.kit.clone(),
        }
    }
}

/// Selects the closed cross-file scheduler from `connections.host_workers()` and `closed_workers`.
fn select_closed_scheduler<S, K>(
    connections: QueryRunConnections,
    closed_workers: WorkerCount,
    scheduler: &S,
    kit: &K,
) -> ClosedSpreadScheduler<S, SequentialScheduler<K>>
where
    S: SchedulerPort + Clone,
    K: Instruments,
{
    let host_cap = u32::from(connections.host_workers()).max(1_u32);
    let effective_closed = u32::from(closed_workers).min(host_cap);
    if effective_closed <= 1_u32 {
        ClosedSpreadScheduler::Single(SequentialScheduler::new(kit.clone()))
    } else {
        ClosedSpreadScheduler::Pooled(scheduler.clone())
    }
}

/// Supplied collaborators handed into the single private [`compose`] function.
pub(crate) struct QueryRunParts<K, B, S, M, C, R>
where
    K: Instruments,
{
    /// Registered language connections in ordinal order (shared by openers and language port).
    linked: Arc<[LanguageConnection]>,
    /// Pre-built kernel services reused across scan, cross-file, load, and validate.
    kernels: KernelServices<K>,
    /// Shared store factory.
    stores: SdkStores<K>,
    /// Root-accurate missing-contribution resolver for cross-file collection.
    missing: M,
    /// Cross-file rule budget guard (`UnboundedBudget` for `Linter`, `ResidentBudget` for `run`).
    budget: B,
    /// File-scan worker scheduler.
    scheduler: S,
    /// Requested closed cross-file worker count (clamped against `connections.host_workers()`).
    closed_workers: WorkerCount,
    /// Findings cache port.
    cache: C,
    /// Session report sink port.
    session_report: R,
    /// Measuring kit.
    kit: K,
}

/// Concrete closed-spread scheduler alias returned by [`compose`].
type SdkClosedScheduler<S, K> = ClosedSpreadScheduler<S, SequentialScheduler<K>>;

/// Concrete composed parts alias returned by [`compose`].
type SdkComposed<K, B, S, M, Ld, Pg, C, R, V> =
    ComposedParts<K, B, S, SdkClosedScheduler<S, K>, M, Ld, Pg, C, R, SdkRefusal<V>>;

/// Concrete `QueryUseCaseImpl` alias instantiated from [`ComposedParts`].
type SdkQueryUseCase<K, B, S, CS, Co, M, Ld, Pg, C, R, Rf> =
    ryo_query::inbound::use_cases::query::use_case::QueryUseCaseImpl<
        SdkQueryEnv<K, B, S, CS, Co, M, Ld, Pg, C, R, Rf>,
    >;

/// Single composition function wiring the full scan, cross-file, load, globs, and refusal stack
/// once from its supplied connections and parts (shared by `Linter::new`, `Linter::instrumented`,
/// `query::run`, and `query::run_instrumented`).
fn compose<K, B, S, M, C, R>(
    connections: QueryRunConnections,
    parts: QueryRunParts<K, B, S, M, C, R>,
) -> SdkComposed<K, B, S, M, impl LoadPort, impl PathGlobsPort, C, R, impl ValidateUseCase>
where
    K: Instruments,
    B: RuleBudget,
    S: SchedulerPort + Clone,
    M: MissingContribution,
{
    let kit = parts.kit;
    let kernels = parts.kernels;

    let language = SharedLanguage(Arc::new(LanguagePortService::new(
        Languages(parts.linked.to_vec()),
        kit.clone(),
    )));

    let parse = ParseService::new(kernels.syntax, kit.clone());
    let loader = LoadService::<SdkLoadEnv<K>>::new(
        parse,
        kernels.lower.clone(),
        kernels.prepare.clone(),
        TermsService,
        kit.clone(),
    );
    let load = SharedLoad(Arc::new(ryo_query::outbound::load::factory::programs(
        loader,
        kit.clone(),
    )));

    let validator = ryo_validate::inbound::use_cases::validate::use_case::ValidateUseCaseImpl::<
        ryo_validate::inbound::use_cases::validate::use_case::ValidatePorts<_, _, _, K>,
    >::new(
        ryo_validate::outbound::check::factory::ryoql(kernels.check, kit.clone()),
        ryo_validate::outbound::judge::factory::plan(kernels.lower.clone(), kit.clone()),
        language.clone(),
        kit.clone(),
    );
    let refusal = SharedRefusal(Arc::new(SdkRefusal::new(validator)));

    let bind = BindService::<SdkBindEnv<K>>::new(
        kernels.lower,
        kernels.prepare,
        CatalogService,
        kit.clone(),
    );
    let screen = SharedScreen(Arc::new(ScreenService::<SdkScreenEnv<K>>::new(
        ScreenParts {
            price: PriceService::new(kit.clone()),
            clauses: ClausesService::new(kit.clone()),
            witness_run: WitnessRunService::new(kit.clone()),
            compare: kernels.compare,
            catalog: CatalogService,
            description: DescriptionService,
            operators: kernels.operators.clone(),
            instruments: kit.clone(),
        },
    )));
    let pass =
        ScreeningPassService::<SdkPassEnv<K>>::new(screen.clone(), SymbolTableService, kit.clone());
    let locate = LocateService::new(kit.clone());
    let openers = RegisteredOpeners::from_shared(parts.linked);
    let scan = SharedScan(Arc::new(ScanService::<SdkScanEnv<K>>::new(ScanParts {
        pass,
        run: kernels.run.clone(),
        stores: parts.stores.clone(),
        bind,
        prepare_screens: screen,
        locate: locate.clone(),
        catalog: CatalogService,
        terms: TermsService,
        operators: kernels.operators.clone(),
        symbols: SymbolTableService,
        openers,
        instruments: kit.clone(),
    })));
    let closed_scheduler =
        select_closed_scheduler(connections, parts.closed_workers, &parts.scheduler, &kit);
    let cross_file = SharedCrossFile(Arc::new(
        CrossFileService::<SdkCrossFileEnv<K, B, _, M>>::new(CrossFileParts {
            language: language.clone(),
            stores: parts.stores,
            catalog: CatalogService,
            description: DescriptionService,
            operators: kernels.operators,
            symbols: SymbolTableService,
            run: kernels.run,
            locate,
            spread: SchedulerCrossFileSpread::new(closed_scheduler, kit.clone()),
            budget: parts.budget,
            missing: parts.missing,
            instruments: kit.clone(),
        }),
    ));
    let path_globs = SharedPathGlobs(Arc::new(ryo_query::outbound::path_globs::factory::globset(
        kit.clone(),
    )));
    ComposedParts {
        scan,
        cross_file,
        language,
        load,
        path_globs,
        cache: parts.cache,
        session_report: SharedSessionReport(Arc::new(parts.session_report)),
        refusal,
        scheduler: parts.scheduler,
        kit,
    }
}

/// Collects static skipped directory names across all registered languages.
fn language_skips_of(linked: &[LanguageConnection]) -> Arc<[FilePath]> {
    Languages(linked.to_vec())
        .skipped()
        .into_keys()
        .map(|directory| FilePath::from(String::from(<&str>::from(directory))))
        .collect()
}

/// Builds a `QueryUseCaseImpl` from already-composed shared parts and a concrete `corpus`.
fn instantiate_query_use_case<K, B, S, CS, Co, M, Ld, Pg, C, R, Rf>(
    parts: &ComposedParts<K, B, S, CS, M, Ld, Pg, C, R, Rf>,
    corpus: Co,
) -> SdkQueryUseCase<K, B, S, CS, Co, M, Ld, Pg, C, R, Rf>
where
    K: Instruments,
    B: RuleBudget,
    S: SchedulerPort + Clone,
    CS: SchedulerPort,
    Co: CorpusPort,
    M: MissingContribution,
    Ld: LoadPort,
    Pg: PathGlobsPort,
    C: CachePort + Clone,
    R: SessionReportPort,
    Rf: RefusalPort,
{
    ryo_query::inbound::use_cases::query::use_case::QueryUseCaseImpl::new(
        ryo_query::inbound::use_cases::query::use_case::QueryPorts {
            scan: parts.scan.clone(),
            cross_file: parts.cross_file.clone(),
            language: parts.language.clone(),
            load: parts.load.clone(),
            corpus,
            path_globs: parts.path_globs.clone(),
            cache: parts.cache.clone(),
            session_report: parts.session_report.clone(),
            refusal: parts.refusal.clone(),
            scheduler: parts.scheduler.clone(),
        },
        parts.kit.clone(),
    )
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
    let linked = languages.into_shared();
    let language_skips = language_skips_of(&linked);
    let shared_cache = SharedKeptRun::new(cache);
    let disk_factory = SdkDiskCorpusFactory {
        language_skips,
        cache: shared_cache.clone(),
        kit: kit.clone(),
        open_corpus: build_ignore_corpus::<K>,
        corpus: PhantomData,
    };
    let missing = SdkMissingContribution::new(disk_factory.clone());
    let closed_workers = shared_cache.closed_workers(pool.workers);
    let scheduler = PoolScheduler::from_owned_pool(pool, kit.clone());
    let stores = Stores::new(ColumnPoolService::new(kit.clone()), kit.clone());
    let kernels = build_kernel_services(&kit);

    let parts = compose(
        connections,
        QueryRunParts {
            linked,
            kernels,
            stores,
            missing,
            budget: UnboundedBudget::new(kit.clone()),
            scheduler,
            closed_workers,
            cache: shared_cache.clone(),
            session_report: report,
            kit: kit.clone(),
        },
    );

    let given_corpus = ryo_query::outbound::corpus::factory::memory(
        Vec::new(),
        GivenProjectInventory::default(),
        kit.clone(),
    );
    let given_use_case = instantiate_query_use_case(&parts, given_corpus);
    let rooted = RootedQuery::new(
        given_use_case,
        move |root: RootPath| {
            let corpus = RoundDiskCorpus::new(root, disk_factory.clone());
            let use_case = instantiate_query_use_case(&parts, corpus.clone());
            RootEntry { use_case, corpus }
        },
        shared_cache,
    );
    kit.leave(start, &[]);
    let measured = Measured { inner: rooted, kit };
    Linter {
        inner: Box::new(measured),
    }
}

/// Composes `RowsUseCaseImpl` once for a single `query::run` or `query::run_instrumented` call
/// over the host `sysinfo` memory probe, probing `memory.budget()` exactly once.
pub(super) fn build_and_run_rows<L, K, S>(
    connections: QueryRunConnections,
    languages: LanguageRegistrations<L>,
    pool: &WorkerPool<S>,
    memory: MemoryBudget,
    request: RunRequest,
    kit: K,
) -> Result<RunReport, RowsError>
where
    L: Instruments,
    K: Instruments,
    S: SchedulerPort + 'static,
{
    let memory_port = ryo_query::outbound::memory::factory::sysinfo(memory, kit.clone());
    build_and_run_rows_with_memory(connections, languages, pool, memory_port, request, kit)
}

/// Composes `RowsUseCaseImpl` over an injected [`MemoryPort`] so `memory.budget()` is probed
/// exactly once and any probe failure propagates cleanly as [`RowsError::Io`].
pub(super) fn build_and_run_rows_with_memory<L, K, S, M>(
    connections: QueryRunConnections,
    languages: LanguageRegistrations<L>,
    pool: &WorkerPool<S>,
    memory_port: M,
    request: RunRequest,
    kit: K,
) -> Result<RunReport, RowsError>
where
    L: Instruments,
    K: Instruments,
    S: SchedulerPort + 'static,
    M: MemoryPort + 'static,
{
    if request.root.to_str().is_none() {
        return Err(RowsError::PathNotText { path: request.root });
    }
    let linked = languages.into_shared();
    let named =
        collect_named_declarations(&linked).map_err(|reason| RowsError::Query { reason })?;
    let captured_budget = memory_port.budget().map_err(|err| RowsError::Io {
        what: Port::Memory,
        reason: ReadFailure::from(err.to_string()),
    })?;
    let shared_memory = SharedMemory::new(memory_port);
    let resident_budget = ResidentBudget::new(shared_memory.clone(), captured_budget, kit.clone());
    let fixed_memory = FixedBudgetMemory::new(shared_memory, captured_budget);

    let language_skips = language_skips_of(&linked);
    let cache = SharedKeptRun::new(build_off_with(kit.clone()));
    let disk_factory = SdkDiskCorpusFactory {
        language_skips,
        cache: cache.clone(),
        kit: kit.clone(),
        open_corpus: build_ignore_corpus::<K>,
        corpus: PhantomData,
    };
    let root_key = canonical_root_key(&request.root)
        .unwrap_or_else(|| RootPath::from(request.root.to_string_lossy().into_owned()));
    let corpus = RoundDiskCorpus::new(root_key, disk_factory.clone());
    let missing = SdkMissingContribution::new(disk_factory);

    let kernels = build_kernel_services(&kit);
    let headings = SdkHeadings::new(kernels.check.clone(), kernels.lower.clone(), named);
    let scheduler = PoolScheduler::from_pool(pool, kit.clone());
    let stores = Stores::new(ColumnPoolService::new(kit.clone()), kit.clone());

    let parts = compose(
        connections,
        QueryRunParts {
            linked,
            kernels,
            stores,
            missing,
            budget: resident_budget,
            scheduler,
            closed_workers: pool.workers,
            cache,
            session_report: ryo_query::outbound::session_report::factory::off(kit.clone()),
            kit: kit.clone(),
        },
    );
    let rows = ryo_query::inbound::use_cases::rows::use_case::RowsUseCaseImpl::<
        SdkRowsEnv<_, _, _, _, _, _, _, _, _, _, _, _>,
    >::new(
        ryo_query::inbound::use_cases::rows::use_case::RowsPorts {
            scan: parts.scan,
            cross_file: parts.cross_file,
            language: parts.language,
            load: parts.load,
            corpus,
            path_globs: parts.path_globs,
            cache: parts.cache,
            session_report: parts.session_report,
            refusal: parts.refusal,
            scheduler: parts.scheduler,
            memory: fixed_memory,
            headings,
        },
        kit,
    );
    rows.rows(request)
}
