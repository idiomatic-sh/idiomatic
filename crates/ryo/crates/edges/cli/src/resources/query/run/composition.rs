//! Composition root for `query run`: wires `RowsUseCaseImpl`, `ScanService`, `CrossFileService`,
//! `ValidateUseCaseImpl` (for `CliRefusal`), `CliHeadings`, `CliOpeners`, one shared `Stores`,
//! and one shared `SchedulerPort` with zero SDK dependency.

use core::fmt;
use core::marker::PhantomData;
use std::sync::Arc;

use instrumentation::Instruments;
use ryo_engine::{
    ClausesService, CrossFileEnv, CrossFileParts, CrossFileService, MissingContribution,
    PriceService, ProjectPopulation, RuleBudget, Scan as _, ScanEnv, ScanParts, ScanResult,
    ScanService, Screen, ScreenEnv, ScreenFile, ScreenParts, ScreenRequirements, ScreenScratch,
    ScreenService, ScreenTarget, ScreeningPassEnv, ScreeningPassService, Screens, Verdict,
    WholeFileOpeners, WholeFileWorker, WitnessRunService, WorkerFile,
};
use ryo_language::{
    ByteSlice, Bytes, Demand, Dictionary, FactAnswer, FactSource, FileCompleteness, FilePath,
    FileProject, FileRows, FillCompleteness, Intern, LanguageConnection, LanguageError,
    LanguageNumber, LanguagePort, LanguagePortService, Languages, LinkedNames, ManifestReading,
    NamedRequest, NumberedConsumer, NumberedFile, NumberedReader, ProjectAnswer, ProjectEntries,
    ProjectToRead, RenderOutcome, RenderRequest, RootPath, SymbolTableService, Symbols, TableFill,
    ToolMessage, TypedReader, UnknownReasons, VisitRequest, WalkError,
};
use ryo_operators::{
    CompareService, KernelsService, OperatorCatalogService, PrepareService, RuleOrdinal,
    RunService, StopsService,
};
use ryo_plan::lower::service::{LowerEnv, LowerParts};
use ryo_plan::partition::service::PartitionService;
use ryo_plan::passes::service::PassesService;
use ryo_plan::{
    BindingNumber, JudgedQuery, Lower, LowerRequest, LowerService, Plan, PlanError, StepNodes,
    WorkerRule,
};
use ryo_programs::bind::service::BindEnv;
use ryo_programs::load::service::LoadEnv;
use ryo_programs::{BindService, BoundPrograms, LoadService, Programs};
use ryo_query::inbound::use_cases::rows::interface::RowsUseCase;
use ryo_query::inbound::use_cases::rows::use_case::{RowsEnv, RowsPorts, RowsUseCaseImpl};
use ryo_query::outbound::corpus::types::OriginatingRoot;
use ryo_query::outbound::memory::errors::MemoryError;
use ryo_query::outbound::query_headings::types::Heading;
use ryo_query::outbound::scheduler::types::{JobCount, JobNumber, Spread};
use ryo_query::{
    CachePort, CorpusPort, LoadPort, MemoryBudget, MemoryBytes, MemoryPort, Message, PathGlobsPort,
    Port, QueryHeadingsError, QueryHeadingsPort, ReadFailure, Refusal, RefusalPort, RequestHosts,
    ResidentBudget, RowsError, SchedulerCrossFileSpread, SchedulerError, SchedulerPort,
    SessionReportPort, SkippedDirectories, WorkersAsked,
};
use ryo_relations::{
    CatalogService, DescriptionService, HostedRelation, KindVocabularies, RelationName, RowWriter,
    TermsService,
};
use ryo_ryoql::check::service::CheckEnv;
use ryo_ryoql::syntax::errors::SyntaxError;
use ryo_ryoql::syntax::interface::Syntax;
use ryo_ryoql::syntax::service::{
    SyntaxEnv, query_source_id_text, root as query_root, sites as trace_sites,
};
use ryo_ryoql::syntax::types::{
    FragmentProgram, ParsedQueryBundle, QuerySourceId, QueryView, WrittenProgram,
};
use ryo_ryoql::{
    Attribution, ByteOffset, Check, CheckError, CheckService, CheckedQuery, NamedRelationSchema,
    ParseService, ParsedModules, QueryOrigin, QueryRequest as RyoQlCheckRequest, QuerySpan,
    QuerySummary, RefusalMessage, RefusedQuery, RyoQlQuery, SyntaxService,
};
use ryo_store::{ColumnPoolService, PackedTable, Store, Stores};
use ryo_table::{ColumnName, ShapeColumn};
use ryo_tree::LocateService;
use ryo_validate::inbound::use_cases::validate::interface::ValidateUseCase;
use ryo_validate::inbound::use_cases::validate::use_case::{ValidatePorts, ValidateUseCaseImpl};
use ryo_validate::{ValidateError, ValidateRequest};

/// Root document identifier assigned to standalone RyoQL queries.
const ROOT_SOURCE_ID: &str = "<query>";

/// Concrete store factory backed by `ryo_store`.
type CliStores<I> = Stores<ColumnPoolService<I>, I>;
/// Concrete worker store yielded by [`CliStores`].
type CliWorkerStore<I> = Store<ColumnPoolService<I>, I>;
/// Concrete project population shared between scan and cross-file services.
type CliProjectPopulation<I> = ProjectPopulation<PackedTable, I, SymbolTableService>;
/// Concrete operator runner shared by scan and cross-file services.
type CliRun<I> = RunService<KernelsService<CompareService<I>, I>, StopsService<I>, I>;
/// Concrete operator preparer shared by load and bind services.
type CliPrepare<I> = PrepareService<KernelsService<CompareService<I>, I>, I>;

/// One process-scoped worker pool handle shared by `RowsUseCase` and `CrossFileService`.
#[derive(Debug)]
pub(crate) struct Pool<S> {
    /// Shared scheduler handle passed to both scan and cross-file spread.
    pub(crate) scheduler: Arc<S>,
}

/// Builds the run's single Rayon worker pool from `edge.machine`.
#[must_use = "pass Pool into composition::build"]
pub(crate) fn pool<I>(edge: &crate::edge::Edge, kit: I) -> Pool<impl SchedulerPort + 'static>
where
    I: Instruments,
{
    let count = u32::from(edge.machine).max(1_u32);
    let scheduler = Arc::new(ryo_query::outbound::scheduler::factory::rayon(
        WorkersAsked::from(count),
        kit,
    ));
    Pool { scheduler }
}

/// Zero-erasure `Arc` wrapper sharing one [`Syntax`] service across parse and check collaborators.
#[derive(Debug)]
pub(crate) struct SharedSyntax<T>(pub(crate) Arc<T>);

impl<T> Clone for SharedSyntax<T> {
    fn clone(&self) -> Self {
        Self(Arc::clone(&self.0))
    }
}

impl<T: Syntax> Syntax for SharedSyntax<T> {
    fn read(&self, text: QueryView<'_>) -> Result<WrittenProgram, SyntaxError> {
        self.0.read(text)
    }

    fn read_bundle(&self, bundle: &RyoQlQuery) -> Result<ParsedQueryBundle, SyntaxError> {
        self.0.read_bundle(bundle)
    }

    fn read_fragment(
        &self,
        source_id: &QuerySourceId,
        text: QueryView<'_>,
    ) -> Result<FragmentProgram, SyntaxError> {
        self.0.read_fragment(source_id, text)
    }

    fn read_root(&self, bundle: &RyoQlQuery) -> Result<WrittenProgram, SyntaxError> {
        self.0.read_root(bundle)
    }
}

/// Zero-erasure `Arc` wrapper sharing one [`Check`] service across validation and headings.
#[derive(Debug)]
struct SharedCheck<T>(Arc<T>);

impl<T> Clone for SharedCheck<T> {
    fn clone(&self) -> Self {
        Self(Arc::clone(&self.0))
    }
}

impl<T: Check> Check for SharedCheck<T> {
    fn check(&self, request: RyoQlCheckRequest) -> Result<CheckedQuery, CheckError> {
        self.0.check(request)
    }

    fn check_parsed(
        &self,
        request: RyoQlCheckRequest,
        modules: &ParsedModules,
    ) -> Result<CheckedQuery, CheckError> {
        self.0.check_parsed(request, modules)
    }

    fn locate(&self, query: &CheckedQuery, word: QueryView<'_>) -> Attribution {
        self.0.locate(query, word)
    }

    fn summary(&self, query: &CheckedQuery) -> QuerySummary {
        self.0.summary(query)
    }
}

/// Zero-erasure `Arc` wrapper sharing one [`Lower`] service across load, bind, validate, and headings.
#[derive(Debug)]
pub(crate) struct SharedLower<T>(pub(crate) Arc<T>);

impl<T> Clone for SharedLower<T> {
    fn clone(&self) -> Self {
        Self(Arc::clone(&self.0))
    }
}

impl<T: Lower> Lower for SharedLower<T> {
    fn lower(&self, request: LowerRequest<'_>) -> Plan {
        self.0.lower(request)
    }

    fn logical<R>(
        &self,
        plan: &Plan,
        rules: &[WorkerRule],
        then: impl FnOnce(&ryo_operators::LogicalProgram<'_>, StepNodes) -> R,
    ) -> R {
        self.0.logical(plan, rules, then)
    }

    fn judge(
        &self,
        query: &CheckedQuery,
        kinds: &KindVocabularies,
    ) -> Result<JudgedQuery, PlanError> {
        self.0.judge(query, kinds)
    }
}

/// Zero-erasure `Arc` wrapper sharing one [`Screen`] service between screening pass and scan prep.
#[derive(Debug)]
pub(crate) struct SharedScreen<T>(Arc<T>);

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

/// Zero-erasure `Arc` wrapper sharing one [`LanguagePort`] across rows, cross-file, and validate.
#[derive(Debug)]
pub(crate) struct SharedLanguage<T>(Arc<T>);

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

/// Zero-erasure `Arc` wrapper sharing one [`SchedulerPort`] between `RowsPorts` and cross-file spread.
#[derive(Debug)]
pub(crate) struct SharedScheduler<S>(pub(crate) Arc<S>);

impl<S> Clone for SharedScheduler<S> {
    fn clone(&self) -> Self {
        Self(Arc::clone(&self.0))
    }
}

impl<S: SchedulerPort> SchedulerPort for SharedScheduler<S> {
    fn spread<J, T, F>(&self, jobs: Vec<J>, work: F) -> Result<Spread<T>, SchedulerError>
    where
        J: Send,
        T: Send,
        F: Fn(JobNumber, J) -> T + Sync,
    {
        self.0.spread(jobs, work)
    }

    fn on_owner<T, F>(&self, work: F) -> Result<T, SchedulerError>
    where
        T: Send,
        F: FnOnce() -> T + Send,
    {
        self.0.on_owner(work)
    }

    fn spread_workers<T, F>(&self, limit: JobCount, work: F) -> Result<Spread<T>, SchedulerError>
    where
        T: Send,
        F: Fn(JobNumber, JobCount) -> T + Sync,
    {
        self.0.spread_workers(limit, work)
    }
}

/// Static [`SyntaxEnv`] binding the CLI's injected kit `I`.
#[derive(Debug)]
pub(crate) struct CliSyntax<I>(PhantomData<fn() -> I>);

impl<I: Instruments> SyntaxEnv for CliSyntax<I> {
    type Instruments = I;
}

/// Static [`CheckEnv`] binding shared syntax, relation catalog, operator catalog, and kit `I`.
#[derive(Debug)]
pub(crate) struct CliCheck<I>(PhantomData<fn() -> I>);

impl<I: Instruments> CheckEnv for CliCheck<I> {
    type Syntax = SharedSyntax<SyntaxService<CliSyntax<I>>>;
    type Catalog = CatalogService;
    type Operators = OperatorCatalogService<I>;
    type Instruments = I;
}

/// Static [`LowerEnv`] binding plan lowering collaborators and kit `I`.
#[derive(Debug)]
pub(crate) struct CliLower<I>(PhantomData<fn() -> I>);

impl<I: Instruments> LowerEnv for CliLower<I> {
    type Compare = CompareService<I>;
    type Catalog = CatalogService;
    type Description = DescriptionService;
    type Terms = TermsService;
    type Operators = OperatorCatalogService<I>;
    type Passes = PassesService<I>;
    type Partition = PartitionService<I>;
    type Instruments = I;
}

/// Static [`LoadEnv`] binding parsing, lowering, preparation, terms, and kit `I`.
#[derive(Debug)]
struct CliLoad<I>(PhantomData<fn() -> I>);

impl<I: Instruments> LoadEnv for CliLoad<I> {
    type Parse = ParseService<SharedSyntax<SyntaxService<CliSyntax<I>>>, I>;
    type Lower = SharedLower<LowerService<CliLower<I>>>;
    type Prepare = CliPrepare<I>;
    type Terms = TermsService;
    type Instruments = I;
}

/// Static [`BindEnv`] binding lowering, preparation, catalog, and kit `I`.
#[derive(Debug)]
pub(crate) struct CliBind<I>(PhantomData<fn() -> I>);

impl<I: Instruments> BindEnv for CliBind<I> {
    type Lower = SharedLower<LowerService<CliLower<I>>>;
    type Prepare = CliPrepare<I>;
    type Catalog = CatalogService;
    type Instruments = I;
}

/// Static [`ScreenEnv`] binding pricing, clauses, witness checks, and static catalogs.
#[derive(Debug)]
pub(crate) struct CliScreenEnv<I>(PhantomData<fn() -> I>);

impl<I: Instruments> ScreenEnv for CliScreenEnv<I> {
    type Price = PriceService<I>;
    type Clauses = ClausesService<I>;
    type WitnessRun = WitnessRunService<I>;
    type Compare = CompareService<I>;
    type Catalog = CatalogService;
    type Description = DescriptionService;
    type Operators = OperatorCatalogService<I>;
    type Instruments = I;
}

/// Static [`ScreeningPassEnv`] binding shared screen, symbol table, and kit `I`.
#[derive(Debug)]
pub(crate) struct CliPassEnv<I>(PhantomData<fn() -> I>);

impl<I: Instruments> ScreeningPassEnv for CliPassEnv<I> {
    type Screen = SharedScreen<ScreenService<CliScreenEnv<I>>>;
    type Symbols = SymbolTableService;
    type Instruments = I;
}

/// Sized forwarding wrapper allowing a borrowed `&mut dyn FactSource` to satisfy
/// `NumberedConsumer::consume<F: FactSource>`.
struct BorrowedFactSource<'a>(&'a mut dyn FactSource);

impl FactSource for BorrowedFactSource<'_> {
    fn completeness(&self) -> FileCompleteness {
        self.0.completeness()
    }

    fn fill(
        &mut self,
        relation: ryo_language::Relation,
        demand: &Demand,
        words: &mut Dictionary,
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
        out: &mut [&mut dyn TableFill],
    ) -> Vec<Result<FileRows, WalkError>> {
        self.0.named(request, out)
    }

    fn notes(&mut self, tree: &ryo_tree::FileTree, bytes: ByteSlice<'_>, out: &mut Bytes) {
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

/// Retained per-worker language reader bridging [`NumberedReader`] onto [`TypedReader`].
struct CliWorkerReader<'s> {
    /// Opened per-language reader reused across every file scanned by this worker.
    inner: Option<Box<dyn NumberedReader + 's>>,
}

impl TypedReader for CliWorkerReader<'_> {
    fn visit(
        &mut self,
        visit: VisitRequest<'_>,
        tree: &mut ryo_tree::FileTree,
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
pub(crate) struct CliWorker<'s, I: Instruments> {
    /// Borrowed scan service receiving each file visit.
    scan: &'s ScanService<CliScanEnv<I>>,
    /// Retained per-worker language reader.
    reader: CliWorkerReader<'s>,
}

impl<I: Instruments>
    WholeFileWorker<CliWorkerStore<I>, LocateService<I>, RequestHosts, CliProjectPopulation<I>>
    for CliWorker<'_, I>
{
    fn scan<O>(
        &mut self,
        file: WorkerFile<
            '_,
            '_,
            CliWorkerStore<I>,
            LocateService<I>,
            RequestHosts,
            CliProjectPopulation<I>,
            O,
        >,
    ) -> ScanResult
    where
        O: FileProject,
    {
        self.scan.visit_file(file, &mut self.reader)
    }
}

/// Opener registry indexing the registered language connections by [`LanguageNumber`].
#[derive(Clone, Debug)]
pub(crate) struct CliOpeners {
    /// Registered connections in provider order, matching `LanguagePortService`.
    registered: Arc<[LanguageConnection]>,
}

impl<I: Instruments>
    WholeFileOpeners<
        CliWorkerStore<I>,
        LocateService<I>,
        RequestHosts,
        CliProjectPopulation<I>,
        ScanService<CliScanEnv<I>>,
    > for CliOpeners
{
    type Worker<'s>
        = CliWorker<'s, I>
    where
        Self: 's,
        ScanService<CliScanEnv<I>>: 's;

    fn open<'s>(
        &'s self,
        number: LanguageNumber,
        scan: &'s ScanService<CliScanEnv<I>>,
    ) -> Self::Worker<'s> {
        let index = usize::try_from(u32::from(number)).unwrap_or(usize::MAX);
        let reader = CliWorkerReader {
            inner: self
                .registered
                .get(index)
                .map(|connection| connection.walk().open()),
        };
        CliWorker { scan, reader }
    }
}

/// Static [`ScanEnv`] binding all scan collaborators, stores, and openers.
#[derive(Debug)]
pub(crate) struct CliScanEnv<I>(PhantomData<fn() -> I>);

impl<I: Instruments> ScanEnv for CliScanEnv<I> {
    type Host = RequestHosts;
    type Project = CliProjectPopulation<I>;
    type Stores = CliStores<I>;
    type Locate = LocateService<I>;
    type Openers = CliOpeners;
    type ScreeningPass = ScreeningPassService<CliPassEnv<I>>;
    type Run = CliRun<I>;
    type Bind = BindService<CliBind<I>>;
    type PrepareScreens = SharedScreen<ScreenService<CliScreenEnv<I>>>;
    type Catalog = CatalogService;
    type Terms = TermsService;
    type Operators = OperatorCatalogService<I>;
    type Symbols = SymbolTableService;
    type Instruments = I;
}

/// Root-accurate [`MissingContribution`] resolver opening a disk corpus for the requested root.
#[derive(Clone, Debug)]
pub(crate) struct CliMissingContribution<I> {
    /// Language directory exclusions.
    skipped: SkippedDirectories,
    /// Measuring kit.
    kit: I,
}

impl<I: Instruments> MissingContribution for CliMissingContribution<I> {
    fn missing_contribution(&self, root: &RootPath, path: &FilePath) -> ToolMessage {
        let corpus = ryo_query::outbound::corpus::factory::ignore(
            root.clone(),
            Vec::new(),
            self.skipped.clone(),
            self.kit.clone(),
        );
        let originating = OriginatingRoot::from(root.clone());
        let failure = corpus.missing_contribution(&originating, path);
        ToolMessage::from(String::from(failure))
    }
}

/// Static [`CrossFileEnv`] parameterized over kit `I`, budget `B`, and shared scheduler `S`.
pub(crate) struct CliCrossFileEnv<I, B, S> {
    /// Measuring kit marker.
    kit: PhantomData<fn() -> I>,
    /// Per-rule resident budget marker.
    budget: PhantomData<fn() -> B>,
    /// Shared scheduler marker.
    scheduler: PhantomData<fn() -> S>,
}

impl<I, B, S> CrossFileEnv for CliCrossFileEnv<I, B, S>
where
    I: Instruments,
    B: RuleBudget,
    S: SchedulerPort,
{
    type Host = RequestHosts;
    type Language = SharedLanguage<LanguagePortService<I>>;
    type Stores = CliStores<I>;
    type Catalog = CatalogService;
    type Description = DescriptionService;
    type Operators = OperatorCatalogService<I>;
    type Symbols = SymbolTableService;
    type Run = CliRun<I>;
    type Locate = LocateService<I>;
    type Spread = SchedulerCrossFileSpread<SharedScheduler<S>, I>;
    type Budget = B;
    type Missing = CliMissingContribution<I>;
    type Instruments = I;
}

/// Returns `true` when `origin` points to an imported module or carries a non-empty trace.
fn is_external_origin(origin: &QueryOrigin) -> bool {
    <&str>::from(query_source_id_text(&origin.source_id)) != ROOT_SOURCE_ID
        || !trace_sites(&origin.trace).is_empty()
}

/// Implements [`RefusalPort`] over any [`ValidateUseCase`], attributing refused queries to source
/// spans and preserving external module/trace origins.
#[derive(Debug)]
pub(crate) struct CliRefusal<V> {
    /// Validator asked when rule lowering refuses a query.
    validator: V,
}

impl<V> CliRefusal<V> {
    /// Wraps `validator` as a [`RefusalPort`].
    #[must_use = "pass CliRefusal into RowsPorts"]
    pub(crate) const fn new(validator: V) -> Self {
        Self { validator }
    }
}

impl<V: ValidateUseCase> RefusalPort for CliRefusal<V> {
    fn refusal(&self, query: &RyoQlQuery, hosted: &[HostedRelation]) -> Refusal {
        let root_len = <&str>::from(query_root(query)).len();
        let whole = QuerySpan {
            start: ByteOffset::from(0_usize),
            end: ByteOffset::from(root_len),
        };
        let request = ValidateRequest {
            text: query.clone(),
            hosted: hosted.to_vec(),
            observations: Vec::new(),
            named: Vec::new(),
        };
        match self.validator.validate(request) {
            Ok(_) => Refusal::Unspanned,
            Err(ValidateError::Refused { error }) => Refusal::Spanned(error),
            Err(ValidateError::Uncompilable { error }) => {
                let rendered = error.to_string();
                let diagnostic = match error.origin {
                    Attribution::Located(origin) if is_external_origin(&origin) => {
                        let invalid = CheckError::Invalid {
                            span: error.span,
                            message: error.message,
                        };
                        CheckError::Located {
                            origin,
                            error: Box::new(invalid),
                        }
                    }
                    Attribution::Located(_) | Attribution::Unlocated => CheckError::Invalid {
                        span: whole,
                        message: RefusalMessage::from(rendered),
                    },
                };
                Refusal::Spanned(RefusedQuery::from(diagnostic))
            }
            Err(ValidateError::UnknownKind {
                reason,
                origin,
                span,
            }) => {
                let invalid = CheckError::Invalid {
                    span,
                    message: reason,
                };
                let diagnostic = match origin {
                    Attribution::Located(origin) if is_external_origin(&origin) => {
                        CheckError::Located {
                            origin,
                            error: Box::new(invalid),
                        }
                    }
                    Attribution::Located(_) | Attribution::Unlocated => invalid,
                };
                Refusal::Spanned(RefusedQuery::from(diagnostic))
            }
        }
    }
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

/// Independent headings preflight adapter implementing [`QueryHeadingsPort`].
pub(crate) struct CliHeadings<I: Instruments> {
    /// Shared RyoQL checker.
    check: SharedCheck<CheckService<CliCheck<I>>>,
    /// Shared plan lowerer/judge.
    lower: SharedLower<LowerService<CliLower<I>>>,
    /// Pre-computed named relation schemas across linked languages.
    named: Vec<NamedRelationSchema>,
}

impl<I: Instruments> fmt::Debug for CliHeadings<I> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct(stringify!(CliHeadings))
            .finish_non_exhaustive()
    }
}

impl<I: Instruments> QueryHeadingsPort for CliHeadings<I> {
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
                named: self.named.clone(),
            })
            .map_err(|error| QueryHeadingsError::Refused {
                reason: Message::from(RefusedQuery::from(error).to_string()),
            })?;
        let judged = self
            .lower
            .judge(&checked, &KindVocabularies(Vec::new()))
            .map_err(|error| match error {
                PlanError::Refused(check_error) => QueryHeadingsError::Refused {
                    reason: Message::from(RefusedQuery::from(check_error).to_string()),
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

/// Shareable handle wrapping one [`MemoryPort`] for `ResidentBudget` and `FixedBudgetMemory`.
#[derive(Debug)]
pub(crate) struct SharedMemory<M>(Arc<M>);

impl<M> Clone for SharedMemory<M> {
    fn clone(&self) -> Self {
        Self(Arc::clone(&self.0))
    }
}

impl<M: MemoryPort> MemoryPort for SharedMemory<M> {
    fn budget(&self) -> Result<MemoryBytes, MemoryError> {
        self.0.budget()
    }

    fn resident_bytes(&self) -> Result<MemoryBytes, MemoryError> {
        self.0.resident_bytes()
    }
}

/// Memory adapter returning one pre-probed budget while forwarding live `resident_bytes()`.
#[derive(Debug)]
pub(crate) struct FixedBudgetMemory<M> {
    /// Live resident-memory probe.
    inner: M,
    /// Captured budget from the single probe.
    captured: MemoryBytes,
}

impl<M: MemoryPort> MemoryPort for FixedBudgetMemory<M> {
    fn budget(&self) -> Result<MemoryBytes, MemoryError> {
        Ok(self.captured)
    }

    fn resident_bytes(&self) -> Result<MemoryBytes, MemoryError> {
        self.inner.resident_bytes()
    }
}

/// Static [`RowsEnv`] binding every composed collaborator for `query run`.
pub(crate) struct CliRowsEnv<I, B, S, Co, Ld, Pg, C, R, Rf, Mem> {
    /// Measuring kit marker.
    kit: PhantomData<fn() -> I>,
    /// Rule budget marker.
    budget: PhantomData<fn() -> B>,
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

impl<I, B, S, Co, Ld, Pg, C, R, Rf, Mem> RowsEnv for CliRowsEnv<I, B, S, Co, Ld, Pg, C, R, Rf, Mem>
where
    I: Instruments,
    B: RuleBudget,
    S: SchedulerPort,
    Co: CorpusPort,
    Ld: LoadPort,
    Pg: PathGlobsPort,
    C: CachePort,
    R: SessionReportPort,
    Rf: RefusalPort,
    Mem: MemoryPort,
{
    type CrossFile = CrossFileService<CliCrossFileEnv<I, B, S>>;
    type Scan = ScanService<CliScanEnv<I>>;
    type Language = SharedLanguage<LanguagePortService<I>>;
    type Load = Ld;
    type Corpus = Co;
    type PathGlobs = Pg;
    type Cache = C;
    type SessionReport = R;
    type Refusal = Rf;
    type Scheduler = SharedScheduler<S>;
    type Memory = Mem;
    type Headings = CliHeadings<I>;
    type Instruments = I;
}

/// Alias for the composed [`RowsPorts`] returned by [`build_ports`].
pub(crate) type CliRowsPorts<I, S, B, Mem, Co, Ld, Pg, C, R, V> =
    RowsPorts<CliRowsEnv<I, B, S, Co, Ld, Pg, C, R, CliRefusal<V>, Mem>>;

/// Probes the host memory budget once and returns the shared memory handle and captured budget.
fn probe_memory<I>(
    memory: MemoryBudget,
    kit: I,
) -> Result<(SharedMemory<impl MemoryPort + 'static>, MemoryBytes), RowsError>
where
    I: Instruments,
{
    let memory_port = ryo_query::outbound::memory::factory::sysinfo(memory, kit);
    let captured_budget = memory_port.budget().map_err(|err| RowsError::Io {
        what: Port::Memory,
        reason: ReadFailure::from(err.to_string()),
    })?;
    Ok((SharedMemory(Arc::new(memory_port)), captured_budget))
}

/// Shared inputs passed to [`build_scan`].
struct ScanBuildInputs<I>
where
    I: Instruments,
{
    /// Registered linked language connections.
    linked: Arc<[LanguageConnection]>,
    /// Shared plan lowerer.
    lower: SharedLower<LowerService<CliLower<I>>>,
    /// Prepared operator builder.
    prepare: CliPrepare<I>,
    /// Operator runner.
    run: CliRun<I>,
    /// Table store factory.
    stores: CliStores<I>,
    /// Value comparator.
    compare: CompareService<I>,
    /// Operator catalog.
    operators: OperatorCatalogService<I>,
    /// Line/column locator.
    locate: LocateService<I>,
}

/// Composes the per-file [`ScanService`] from shared lower, prepare, compare, and operator tools.
fn build_scan<I>(inputs: ScanBuildInputs<I>, kit: &I) -> ScanService<CliScanEnv<I>>
where
    I: Instruments,
{
    let bind =
        BindService::<CliBind<I>>::new(inputs.lower, inputs.prepare, CatalogService, kit.clone());
    let screen = SharedScreen(Arc::new(ScreenService::<CliScreenEnv<I>>::new(
        ScreenParts {
            price: PriceService::new(kit.clone()),
            clauses: ClausesService::new(kit.clone()),
            witness_run: WitnessRunService::new(kit.clone()),
            compare: inputs.compare,
            catalog: CatalogService,
            description: DescriptionService,
            operators: inputs.operators.clone(),
            instruments: kit.clone(),
        },
    )));
    let pass =
        ScreeningPassService::<CliPassEnv<I>>::new(screen.clone(), SymbolTableService, kit.clone());
    ScanService::<CliScanEnv<I>>::new(ScanParts {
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
            registered: inputs.linked,
        },
        instruments: kit.clone(),
    })
}

/// Shared compiler/operator tools reused by `load`, `validate`, `headings`, `scan`, and `cross_file`.
struct QueryTools<I>
where
    I: Instruments,
{
    /// Shared RyoQL syntax service.
    syntax: SharedSyntax<SyntaxService<CliSyntax<I>>>,
    /// Shared RyoQL check service.
    check: SharedCheck<CheckService<CliCheck<I>>>,
    /// Shared plan lowerer.
    lower: SharedLower<LowerService<CliLower<I>>>,
    /// Value comparator.
    compare: CompareService<I>,
    /// Operator catalog.
    operators: OperatorCatalogService<I>,
    /// Operator runner.
    run: CliRun<I>,
    /// Prepared operator builder.
    prepare: CliPrepare<I>,
}

/// Composes the shared RyoQL/plan/operator tools once per run.
fn build_query_tools<I>(kit: &I) -> QueryTools<I>
where
    I: Instruments,
{
    let syntax = SharedSyntax(Arc::new(SyntaxService::<CliSyntax<I>>::new(kit.clone())));
    let compare = CompareService::new(kit.clone());
    let operators = OperatorCatalogService::new(kit.clone());
    let kernels = KernelsService::new(compare.clone(), kit.clone());
    let run = RunService::new(kernels.clone(), StopsService::new(kit.clone()), kit.clone());
    let prepare = PrepareService::new(kernels, kit.clone());
    let lower = SharedLower(Arc::new(LowerService::<CliLower<I>>::new(LowerParts {
        compare: compare.clone(),
        catalog: CatalogService,
        description: DescriptionService,
        terms: TermsService,
        operators: operators.clone(),
        passes: PassesService::new(kit.clone()),
        partition: PartitionService::new(kit.clone()),
        instruments: kit.clone(),
    })));
    let check = SharedCheck(Arc::new(CheckService::<CliCheck<I>>::new(
        syntax.clone(),
        CatalogService,
        operators.clone(),
        kit.clone(),
    )));
    QueryTools {
        syntax,
        check,
        lower,
        compare,
        operators,
        run,
        prepare,
    }
}

/// Builds the complete `RowsPorts` bundle from `edge`, `registered`, `memory`, `pool`, and `kit`.
///
/// Exposed crate-privately so composition tests can verify the injected `Arc<S>` scheduler handle
/// directly without starting a Rayon pool.
///
/// # Errors
///
/// Returns [`RowsError::Query`] if linked languages declare conflicting named relations, or
/// [`RowsError::Io`] if probing the host memory budget fails.
pub(crate) fn build_ports<I, S>(
    edge: &crate::edge::Edge,
    registered: &crate::languages::Registered,
    memory: MemoryBudget,
    pool: Pool<S>,
    kit: I,
) -> Result<
    CliRowsPorts<
        I,
        S,
        impl RuleBudget + 'static,
        impl MemoryPort + 'static,
        impl CorpusPort + 'static,
        impl LoadPort + 'static,
        impl PathGlobsPort + 'static,
        impl CachePort + 'static,
        impl SessionReportPort + 'static,
        impl ValidateUseCase + 'static,
    >,
    RowsError,
>
where
    I: Instruments,
    S: SchedulerPort + 'static,
{
    let linked = registered.shared();
    let named =
        collect_named_declarations(&linked).map_err(|reason| RowsError::Query { reason })?;
    let (shared_memory, captured_budget) = probe_memory(memory, kit.clone())?;
    let resident_budget = ResidentBudget::new(shared_memory.clone(), captured_budget, kit.clone());
    let fixed_memory = FixedBudgetMemory {
        inner: shared_memory,
        captured: captured_budget,
    };

    let language = SharedLanguage(Arc::new(LanguagePortService::new(
        Languages(linked.to_vec()),
        kit.clone(),
    )));
    let tools = build_query_tools(&kit);

    let loader = LoadService::<CliLoad<I>>::new(
        ParseService::new(tools.syntax, kit.clone()),
        tools.lower.clone(),
        tools.prepare.clone(),
        TermsService,
        kit.clone(),
    );
    let load = ryo_query::outbound::load::factory::programs(loader, kit.clone());
    let validator = ValidateUseCaseImpl::<ValidatePorts<_, _, _, I>>::new(
        ryo_validate::outbound::check::factory::ryoql(tools.check.clone(), kit.clone()),
        ryo_validate::outbound::judge::factory::plan(tools.lower.clone(), kit.clone()),
        language.clone(),
        kit.clone(),
    );
    let headings = CliHeadings {
        check: tools.check,
        lower: tools.lower.clone(),
        named,
    };

    let stores = Stores::new(ColumnPoolService::new(kit.clone()), kit.clone());
    let locate = LocateService::new(kit.clone());
    let scan = build_scan(
        ScanBuildInputs {
            linked,
            lower: tools.lower,
            prepare: tools.prepare,
            run: tools.run.clone(),
            stores: stores.clone(),
            compare: tools.compare,
            operators: tools.operators.clone(),
            locate: locate.clone(),
        },
        &kit,
    );

    let shared_scheduler = SharedScheduler(pool.scheduler);
    let cross_file = CrossFileService::<CliCrossFileEnv<I, _, S>>::new(CrossFileParts {
        language: language.clone(),
        stores,
        catalog: CatalogService,
        description: DescriptionService,
        operators: tools.operators,
        symbols: SymbolTableService,
        run: tools.run,
        locate,
        spread: SchedulerCrossFileSpread::new(shared_scheduler.clone(), kit.clone()),
        budget: resident_budget,
        missing: CliMissingContribution {
            skipped: edge.skipped.clone(),
            kit: kit.clone(),
        },
        instruments: kit.clone(),
    });

    Ok(RowsPorts {
        scan,
        cross_file,
        language,
        load,
        corpus: ryo_query::outbound::corpus::factory::ignore(
            edge.start.clone(),
            Vec::new(),
            edge.skipped.clone(),
            kit.clone(),
        ),
        path_globs: ryo_query::outbound::path_globs::factory::globset(kit.clone()),
        cache: ryo_query::outbound::cache::factory::discard(kit.clone()),
        session_report: ryo_query::outbound::session_report::factory::off(kit),
        refusal: CliRefusal::new(validator),
        scheduler: shared_scheduler,
        memory: fixed_memory,
        headings,
    })
}

/// Composes one [`RowsUseCase`] for a single `query run` invocation and returns it boxed.
///
/// # Errors
///
/// Returns [`RowsError`] if named relation schemas conflict or the host memory budget cannot be
/// probed.
pub(crate) fn build<I, S>(
    edge: &crate::edge::Edge,
    registered: &crate::languages::Registered,
    memory: MemoryBudget,
    pool: Pool<S>,
    kit: I,
) -> Result<Box<dyn RowsUseCase>, RowsError>
where
    I: Instruments,
    S: SchedulerPort + 'static,
{
    let ports = build_ports(edge, registered, memory, pool, kit.clone())?;
    Ok(Box::new(RowsUseCaseImpl::new(ports, kit)))
}
