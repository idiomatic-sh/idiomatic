//! Connection wrappers, language reader openers, refusal/headings adapters, and memory probing
//! for `query run`.

use core::fmt;
use std::sync::Arc;

use instrumentation::Instruments;
use ryo_engine::{
    MissingContribution, ProjectPopulation, Scan as _, ScanResult, ScanService, Screen, ScreenFile,
    ScreenRequirements, ScreenScratch, ScreenTarget, Screens, Verdict, WholeFileOpeners,
    WholeFileWorker, WorkerFile,
};
use ryo_language::{
    ByteSlice, Bytes, Demand, Dictionary, FactAnswer, FactSource, FileCompleteness, FilePath,
    FileProject, FileRows, FillCompleteness, Intern, LanguageConnection, LanguageError,
    LanguageNumber, LanguagePort, LinkedNames, ManifestReading, NamedRequest, NumberedConsumer,
    NumberedFile, NumberedReader, ProjectAnswer, ProjectEntries, ProjectToRead, RenderOutcome,
    RenderRequest, RootPath, SymbolTableService, Symbols, TableFill, ToolMessage, TypedReader,
    UnknownReasons, VisitRequest, WalkError,
};
use ryo_operators::RuleOrdinal;
use ryo_plan::{
    BindingNumber, JudgedQuery, Lower, LowerRequest, LowerService, Plan, PlanError, StepNodes,
    WorkerRule,
};
use ryo_programs::{BoundPrograms, Programs};
use ryo_query::outbound::corpus::types::OriginatingRoot;
use ryo_query::outbound::memory::errors::MemoryError;
use ryo_query::outbound::query_headings::types::Heading;
use ryo_query::outbound::scheduler::types::{JobCount, JobNumber, Spread};
use ryo_query::{
    CorpusPort as _, MemoryBudget, MemoryBytes, MemoryPort, Message, Port, QueryHeadingsError,
    QueryHeadingsPort, ReadFailure, Refusal, RefusalPort, RequestHosts, RowsError, SchedulerError,
    SchedulerPort, SkippedDirectories,
};
use ryo_relations::{HostedRelation, KindVocabularies, RowWriter};
use ryo_ryoql::syntax::errors::SyntaxError;
use ryo_ryoql::syntax::interface::Syntax;
use ryo_ryoql::syntax::service::{query_source_id_text, root as query_root, sites as trace_sites};
use ryo_ryoql::syntax::types::{
    FragmentProgram, ParsedQueryBundle, QuerySourceId, QueryView, WrittenProgram,
};
use ryo_ryoql::{
    Attribution, ByteOffset, Check, CheckError, CheckService, CheckedQuery, NamedRelationSchema,
    ParsedModules, QueryOrigin, QueryRequest as RyoQlCheckRequest, QuerySpan, QuerySummary,
    RefusalMessage, RefusedQuery, RyoQlQuery,
};
use ryo_store::{ColumnPoolService, PackedTable, Store};
use ryo_tree::LocateService;
use ryo_validate::inbound::use_cases::validate::interface::ValidateUseCase;
use ryo_validate::{ValidateError, ValidateRequest};

use super::composition::{CliCheck, CliLower, CliScanEnv};

/// Root document identifier assigned to standalone RyoQL queries.
const ROOT_SOURCE_ID: &str = "<query>";

/// Concrete worker store yielded by `Stores`.
type WorkerStore<I> = Store<ColumnPoolService<I>, I>;
/// Concrete project population shared between scan and cross-file services.
type WorkerProjectPopulation<I> = ProjectPopulation<PackedTable, I, SymbolTableService>;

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
pub(super) struct SharedCheck<T>(pub(super) Arc<T>);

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
pub(crate) struct SharedScreen<T>(pub(crate) Arc<T>);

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
pub(crate) struct SharedLanguage<T>(pub(crate) Arc<T>);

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
    WholeFileWorker<WorkerStore<I>, LocateService<I>, RequestHosts, WorkerProjectPopulation<I>>
    for CliWorker<'_, I>
{
    fn scan<O>(
        &mut self,
        file: WorkerFile<
            '_,
            '_,
            WorkerStore<I>,
            LocateService<I>,
            RequestHosts,
            WorkerProjectPopulation<I>,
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
    pub(super) registered: Arc<[LanguageConnection]>,
}

impl<I: Instruments>
    WholeFileOpeners<
        WorkerStore<I>,
        LocateService<I>,
        RequestHosts,
        WorkerProjectPopulation<I>,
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

/// Root-accurate [`MissingContribution`] resolver opening a disk corpus for the requested root.
#[derive(Clone, Debug)]
pub(crate) struct CliMissingContribution<I> {
    /// Language directory exclusions.
    pub(super) skipped: SkippedDirectories,
    /// Measuring kit.
    pub(super) kit: I,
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

/// Whether a diagnostic's [`QueryOrigin`] points to the root query or an external module/trace.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum OriginScope {
    /// Diagnostic originates directly in the root query with an empty trace.
    Root,
    /// Diagnostic originates in an imported module or carries a non-empty trace.
    External,
}

/// Classifies `origin` as [`OriginScope::Root`] or [`OriginScope::External`].
fn origin_scope(origin: &QueryOrigin) -> OriginScope {
    if <&str>::from(query_source_id_text(&origin.source_id)) != ROOT_SOURCE_ID
        || !trace_sites(&origin.trace).is_empty()
    {
        OriginScope::External
    } else {
        OriginScope::Root
    }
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
                    Attribution::Located(origin)
                        if origin_scope(&origin) == OriginScope::External =>
                    {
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
                    Attribution::Located(origin)
                        if origin_scope(&origin) == OriginScope::External =>
                    {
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

/// Independent headings preflight adapter implementing [`QueryHeadingsPort`].
pub(crate) struct CliHeadings<I: Instruments> {
    /// Shared RyoQL checker.
    pub(super) check: SharedCheck<CheckService<CliCheck<I>>>,
    /// Shared plan lowerer/judge.
    pub(super) lower: SharedLower<LowerService<CliLower<I>>>,
    /// Pre-computed named relation schemas across linked languages.
    pub(super) named: Vec<NamedRelationSchema>,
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
    pub(super) inner: M,
    /// Captured budget from the single probe.
    pub(super) captured: MemoryBytes,
}

impl<M: MemoryPort> MemoryPort for FixedBudgetMemory<M> {
    fn budget(&self) -> Result<MemoryBytes, MemoryError> {
        Ok(self.captured)
    }

    fn resident_bytes(&self) -> Result<MemoryBytes, MemoryError> {
        self.inner.resident_bytes()
    }
}

/// Result of probing the host memory budget once for a `query run` execution.
#[derive(Debug)]
pub(super) struct ProbedMemory<M> {
    /// Shared live memory handle.
    pub(super) shared: SharedMemory<M>,
    /// Budget captured from the single host probe.
    pub(super) budget: MemoryBytes,
}

/// Probes the host memory budget once and returns the shared memory handle and captured budget.
pub(super) fn probe_memory<I>(
    memory: MemoryBudget,
    kit: I,
) -> Result<ProbedMemory<impl MemoryPort + 'static>, RowsError>
where
    I: Instruments,
{
    let memory_port = ryo_query::outbound::memory::factory::sysinfo(memory, kit);
    let budget = memory_port.budget().map_err(|err| RowsError::Io {
        what: Port::Memory,
        reason: ReadFailure::from(err.to_string()),
    })?;
    Ok(ProbedMemory {
        shared: SharedMemory(Arc::new(memory_port)),
        budget,
    })
}
