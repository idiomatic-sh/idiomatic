//! Connection wrappers, language reader openers, and refusal/headings/memory adapters
//! for `query run`.

use core::fmt;
use ryo_language::Connected as _;
use ryo_store::column_pool::interface::ColumnPool;
use ryo_store::tables::concepts::answer_rows::service::AnswerService;
use ryo_store::tables::concepts::distinct::service::DistinctService;
use ryo_store::tables::concepts::kept_indexes::service::IndexService;
use ryo_store::tables::concepts::packed_table::service::ReceiveService;
use ryo_store::tables::concepts::packed_words::service::WordEncoder;
use ryo_store::tables::concepts::population::service::PopulationService;
use ryo_store::tables::concepts::prepared_shape::service::ShapeService;
use ryo_store::tables::concepts::store::service::PackService;
use ryo_store::tables::concepts::store::types::StoreParts;
use ryo_store::tables::concepts::stores::interface::WorkerBuilder;
use ryo_store::tables::concepts::stores::types::WorkerLease;
use ryo_store::tables::concepts::worker_column::service::ColumnService;
use ryo_store::tables::concepts::worker_room::service::RoomService;
use ryo_store::tables::concepts::worker_room::types::WorkerRoom;
use ryo_store::tables::concepts::worker_table::service::TableService;
use ryo_store::tables::concepts::worker_writer::service::WriterService;
use ryo_store::tables::service::StoreService;
use std::rc::Rc;
use std::sync::Arc;

use instrumentation::Instruments;
use ryo_engine::{
    MissingContribution, Screen, ScreenFile, ScreenRequirements, ScreenScratch, ScreenTarget,
    Screens, Verdict, WholeFileOpeners,
};
use ryo_language::{
    ByteSlice, Bytes, Demand, Dictionary, FactAnswer, FactSource, FileCompleteness, FilePath,
    FileRows, FillCompleteness, Intern, LanguageConnection, LanguageError, LanguageNumber,
    LanguagePort, LinkedNames, ManifestReading, NamedRequest, NumberedConsumer, NumberedFile,
    NumberedReader, ProjectAnswer, ProjectEntries, ProjectToRead, RenderOutcome, RenderRequest,
    RootPath, Symbols, TableFill, ToolMessage, TypedReader, UnknownReasons, VisitRequest,
    WalkError,
};
use ryo_operators::RuleOrdinal;
use ryo_plan::{
    BindingNumber, JudgedQuery, LowerRequest, LowerServicePort, Plan, PlanError, StepNodes,
    WorkerRule,
};
use ryo_programs::{BoundPrograms, Programs};
use ryo_query::outbound::corpus::types::OriginatingRoot;
use ryo_query::outbound::memory::errors::MemoryError;
use ryo_query::outbound::query_headings::types::Heading;
use ryo_query::outbound::scheduler::types::{JobCount, JobNumber, Spread};
use ryo_query::{
    CorpusPort, MemoryBytes, MemoryPort, Message, QueryHeadingsError, QueryHeadingsPort, Refusal,
    RefusalPort, SchedulerError, SchedulerPort, SkippedDirectories,
};
use ryo_relations::{HostedRelation, KindVocabularies, RowWriter};
use ryo_ryoql::syntax::errors::SyntaxError;
use ryo_ryoql::syntax::interface::Syntax;
use ryo_ryoql::syntax::service::{query_source_id_text, root as query_root, sites as trace_sites};
use ryo_ryoql::syntax::types::{
    FragmentProgram, ParsedQueryBundle, QuerySourceId, QueryView, WrittenProgram,
};
use ryo_ryoql::{
    Attribution, ByteOffset, Check, CheckError, CheckedQuery, NamedRelationSchema, ParsedModules,
    QueryOrigin, QueryRequest as RyoQlCheckRequest, QuerySpan, QuerySummary, RefusalMessage,
    RefusedQuery, RyoQlQuery,
};
use ryo_validate::inbound::use_cases::validate::interface::ValidateUseCase;
use ryo_validate::{ValidateError, ValidateRequest};

/// Root document identifier assigned to standalone RyoQL queries.
const ROOT_SOURCE_ID: &str = "<query>";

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
pub(crate) struct SharedCheck<T>(pub(super) Arc<T>);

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

/// Zero-erasure `Arc` wrapper sharing one [`LowerServicePort`] service across load, bind, validate, and headings.
#[derive(Debug)]
pub(crate) struct SharedLower<T>(pub(crate) Arc<T>);

impl<T> Clone for SharedLower<T> {
    fn clone(&self) -> Self {
        Self(Arc::clone(&self.0))
    }
}

impl<T: LowerServicePort> LowerServicePort for SharedLower<T> {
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
    type Instruments = T::Instruments;
    fn connections(&self) -> &[LanguageConnection<Self::Instruments>] {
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
struct BorrowedFactSource<'a, I>(
    // ignore: idiomatic.arch/no-dyn-trait - heterogeneous language-plugin boundary returned by NumberedReader::visit
    // ignore: idiomatic.arch/static-domain-interfaces - FactSource is erased across heterogeneous registered languages by NumberedReader::visit
    &'a mut dyn FactSource<Instruments = I>,
);

impl<I: Instruments> FactSource for BorrowedFactSource<'_, I> {
    type Instruments = I;
    fn completeness(&self) -> FileCompleteness {
        self.0.completeness()
    }

    fn fill(
        &mut self,
        relation: ryo_language::Relation,
        demand: &Demand,
        words: &mut Dictionary<I>,
        // ignore: idiomatic.arch/no-dyn-trait - FactSource contract boundary
        out: &mut dyn TableFill,
    ) -> FactAnswer {
        self.0.fill(relation, demand, words, out)
    }

    fn fills_are_complete(&self) -> FillCompleteness {
        self.0.fills_are_complete()
    }

    fn named(
        &mut self,
        request: NamedRequest<'_, '_, I>,
        // ignore: idiomatic.arch/no-dyn-trait - FactSource contract boundary
        out: &mut [&mut dyn TableFill],
    ) -> Vec<Result<FileRows, WalkError>> {
        self.0.named(request, out)
    }

    fn notes(&mut self, tree: &ryo_tree::FileTree<I>, bytes: ByteSlice<'_>, out: &mut Bytes) {
        self.0.notes(tree, bytes, out);
    }

    fn render(
        &mut self,
        request: RenderRequest<'_>,
        words: &mut Dictionary<I>,
    ) -> Result<RenderOutcome, WalkError> {
        self.0.render(request, words)
    }
}

/// Retained per-worker language reader bridging [`NumberedReader`] onto [`TypedReader`].
pub(crate) struct CliWorkerReader<'s, I> {
    /// Opened per-language reader reused across every file scanned by this worker.
    // ignore: idiomatic.arch/no-dyn-trait - heterogeneous language-plugin boundary opened from LanguageConnection::walk
    // ignore: idiomatic.arch/static-domain-interfaces - NumberedReader is erased across heterogeneous registered languages by LanguageConnection::walk
    inner: Option<Box<dyn NumberedReader<Instruments = I> + 's>>,
}

impl<I: Instruments> TypedReader for CliWorkerReader<'_, I> {
    type Instruments = I;
    fn visit(
        &mut self,
        visit: VisitRequest<'_>,
        tree: &mut ryo_tree::FileTree<I>,
        symbols: &mut Symbols,
        consume: &mut impl NumberedConsumer<Instruments = I>,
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

/// Opener registry indexing the registered language connections by [`LanguageNumber`].
#[derive(Clone, Debug)]
pub(crate) struct CliOpeners<L> {
    /// Registered connections in provider order, matching `LanguagePortService`.
    pub(super) registered: Arc<L>,
}

impl<L: LanguagePort> WholeFileOpeners for CliOpeners<L> {
    type Instruments = L::Instruments;
    type Reader<'s>
        = CliWorkerReader<'s, L::Instruments>
    where
        Self: 's;
    fn open(&self, number: LanguageNumber) -> Self::Reader<'_> {
        let index = usize::try_from(u32::from(number)).unwrap_or(usize::MAX);
        CliWorkerReader {
            inner: self
                .registered
                .connections()
                .get(index)
                .map(|connection| connection.walk().open()),
        }
    }
}

/// Root-accurate [`MissingContribution`] resolver opening a disk corpus through a supplied factory.
#[derive(Clone, Debug)]
pub(crate) struct CliMissingContribution<I, Co> {
    /// Language directory exclusions.
    pub(super) skipped: SkippedDirectories,
    /// Measuring kit.
    pub(super) kit: I,
    /// Corpus opener supplied by `composition::build_ports`.
    pub(super) open_corpus: fn(RootPath, SkippedDirectories, I) -> Co,
}

impl<I: Instruments, Co: CorpusPort> MissingContribution for CliMissingContribution<I, Co> {
    fn missing_contribution(&self, root: &RootPath, path: &FilePath) -> ToolMessage {
        let corpus = (self.open_corpus)(root.clone(), self.skipped.clone(), self.kit.clone());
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
pub(crate) struct CliHeadings<C, L> {
    /// Shared RyoQL checker.
    pub(super) check: C,
    /// Shared plan lowerer/judge.
    pub(super) lower: L,
    /// Pre-computed named relation schemas across linked languages.
    pub(super) named: Vec<NamedRelationSchema>,
}

impl<C, L> fmt::Debug for CliHeadings<C, L> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct(stringify!(CliHeadings))
            .finish_non_exhaustive()
    }
}

impl<C, L> QueryHeadingsPort for CliHeadings<C, L>
where
    C: Check,
    L: LowerServicePort,
{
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
pub(crate) struct SharedMemory<M>(pub(super) Arc<M>);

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

/// Population implementation used by this adapter.
type Pieces<I> = PopulationService<I, RoomService<I>, IndexService<I>>;
/// Shared services of one worker.
type Worker<P, I> =
    TableService<P, I, RoomService<I>, IndexService<I>, ColumnService<I>, Pieces<I>>;
/// A worker store bound to the selected column pool and recorder.
type Store<P, I> = StoreService<
    Worker<P, I>,
    I,
    DistinctService<Worker<P, I>, I>,
    WriterService<Worker<P, I>, I>,
    PackService<I, RoomService<I>, Pieces<I>>,
    ShapeService<I>,
    AnswerService<I>,
    ReceiveService<I>,
>;

/// Bind one worker's services with the recorder chosen by the run.
#[derive(Clone, Debug)]
pub(crate) struct TableWorker<I> {
    /// Shared instrumentation for worker-local services.
    pub(super) kit: I,
}
impl<P: ColumnPool, I: Instruments> WorkerBuilder<P> for TableWorker<I> {
    type Store = Store<P, I>;
    fn build(&self, worker: WorkerLease<P>) -> Self::Store {
        let instruments = self.kit.clone();
        StoreService::new(worker, instruments.clone(), |pool| {
            let room = Rc::new(WorkerRoom::default());
            let rooms = Rc::new(RoomService::new(Rc::clone(&room), instruments.clone()));
            let indexes = Rc::new(IndexService::new(Rc::clone(&room), instruments.clone()));
            let population = Rc::new(PopulationService::new(
                Rc::clone(&rooms),
                Rc::clone(&indexes),
                instruments.clone(),
            ));
            let context = Rc::new(TableService::new(
                pool,
                instruments.clone(),
                Rc::clone(&rooms),
                indexes,
                ColumnService::new(instruments.clone()),
                Rc::clone(&population),
            ));
            StoreParts {
                distinct: DistinctService::new(
                    Rc::clone(&context),
                    ryo_table::row_key::service::RowGrouping::new(instruments.clone()),
                    instruments.clone(),
                ),
                writers: WriterService::new(Rc::clone(&context), instruments.clone()),
                packs: PackService::new(
                    rooms,
                    population,
                    ryo_table::table::service::WordTranslator::new(instruments.clone()),
                    WordEncoder::new(instruments.clone()),
                    instruments.clone(),
                ),
                shapes: ShapeService::new(instruments.clone()),
                answers: AnswerService::new(instruments.clone()),
                receiver: ReceiveService::new(room, instruments.clone()),
                context,
            }
        })
    }
}
