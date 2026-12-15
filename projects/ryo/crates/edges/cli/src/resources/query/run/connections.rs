//! Connection wrappers, language reader openers, and refusal/headings/memory adapters
//! for `query run`.
use core::fmt::{Debug, Formatter, Result as FmtResult};
use instrumentation::Instruments;
use ryo_engine::{
    MissingContribution, ScreenFile, ScreenRequirements, ScreenScratch, ScreenServicePort,
    ScreenTarget, Screens, Verdict, WholeFileOpeners,
};
use ryo_language::{
    Dictionary, FilePath, LanguageConnection, LanguageError, LanguageNumber, LanguagePort,
    LinkedNames, ManifestReading, NumberedConsumer, NumberedReader, ProjectAnswer, ProjectEntries,
    ProjectFileRows, ProjectToRead, RootPath, Symbols, ToolMessage, TypedReader, UnknownReasons,
    VisitRequest, WalkError,
};
use ryo_operators::{LogicalProgram, RuleOrdinal};
use ryo_plan::lower::errors::PlanError;
use ryo_plan::lower::interface::LowerServicePort;
use ryo_plan::lower::types::{
    BindingNumber, JudgedQuery, LowerRequest, Plan, StepNodes, WorkerRule,
};
use ryo_programs::{BoundPrograms, Programs};
use ryo_query::outbound::corpus::types::OriginatingRoot;
use ryo_query::outbound::memory::errors::MemoryError;
use ryo_query::outbound::query_headings::types::Heading;
use ryo_query::outbound::scheduler::types::{JobCount, JobNumber, Spread};
use ryo_query::{
    CorpusOutboundPort, MemoryBytes, MemoryOutboundPort, Message, QueryHeadingsError,
    QueryHeadingsOutboundPort, Refusal, RefusalOutboundPort, SchedulerError, SchedulerOutboundPort,
    SkippedDirectories,
};
use ryo_relations::description::types::{HostedRelation, KindVocabularies};
use ryo_ryoql::ryo_ql_syntax::errors::SyntaxError;
use ryo_ryoql::ryo_ql_syntax::interface::Syntax;
use ryo_ryoql::ryo_ql_syntax::service as ryo_ql_syntax;
use ryo_ryoql::ryo_ql_syntax::types::{
    FragmentProgram, ParsedQueryBundle, QuerySourceId, QueryView, WrittenProgram,
};
use ryo_ryoql::{
    Attribution, ByteOffset, Check, CheckError, CheckedQuery, NamedRelationSchema, ParsedModules,
    QueryOrigin, QueryRequest as RyoQlCheckRequest, QuerySpan, QuerySummary, RefusalMessage,
    RefusedQuery, RyoQlQuery,
};
use ryo_validate::inbound::use_cases::validate::errors::ValidateError;
use ryo_validate::inbound::use_cases::validate::interface::ValidateUseCase;
use ryo_validate::inbound::use_cases::validate::types::ValidateRequest;
use std::sync::Arc;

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
pub(crate) struct SharedCheck<T>(pub(crate) Arc<T>);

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
        then: impl FnOnce(&LogicalProgram<'_>, StepNodes) -> R,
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

/// Zero-erasure `Arc` wrapper sharing one [`ScreenServicePort`] service between screening pass and scan prep.
#[derive(Debug)]
pub(crate) struct SharedScreen<T>(pub(crate) Arc<T>);

impl<T> Clone for SharedScreen<T> {
    fn clone(&self) -> Self {
        Self(Arc::clone(&self.0))
    }
}

impl<T: ScreenServicePort> ScreenServicePort for SharedScreen<T> {
    fn prepare_screens(
        &self,
        programs: &Programs,
        requirements: &ScreenRequirements,
        bound: &BoundPrograms,
        admitted: &[RuleOrdinal],
        target: ScreenTarget<'_>,
        words: &mut Dictionary,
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
        rows: &mut ProjectFileRows,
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

/// Zero-erasure `Arc` wrapper sharing one [`SchedulerOutboundPort`] between `RowsPorts` and cross-file spread.
#[derive(Debug)]
pub(crate) struct SharedScheduler<S>(pub(crate) Arc<S>);

impl<S> Clone for SharedScheduler<S> {
    fn clone(&self) -> Self {
        Self(Arc::clone(&self.0))
    }
}

impl<S: SchedulerOutboundPort> SchedulerOutboundPort for SharedScheduler<S> {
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

/// Retained per-worker language reader bridging [`NumberedReader`] onto [`TypedReader`].
pub(crate) struct CliWorkerReader<'s> {
    /// Opened per-language reader reused across every file scanned by this worker.
    // ignore: idiomatic.arch/no-dyn-trait - heterogeneous language-plugin boundary opened from LanguageConnection::walk
    // ignore: idiomatic.arch/static-domain-interfaces - NumberedReader is erased across heterogeneous registered languages by LanguageConnection::walk
    inner: Option<Box<dyn NumberedReader + 's>>,
}

impl TypedReader for CliWorkerReader<'_> {
    fn visit(
        &mut self,
        visit: VisitRequest<'_>,
        symbols: &mut Symbols,
        consume: &mut impl NumberedConsumer,
    ) -> Result<(), WalkError> {
        let Some(reader) = self.inner.as_mut() else {
            return Err(WalkError::Unsupported);
        };
        reader.visit(visit, symbols, &mut |file, syms| {
            consume.consume(file, syms);
        })
    }
}

/// Opener registry indexing the registered language connections by [`LanguageNumber`].
#[derive(Clone, Debug)]
pub(crate) struct CliOpeners<L> {
    /// Registered connections in provider order, matching `LanguagePortService`.
    pub(crate) registered: Arc<L>,
}

impl<L: LanguagePort> WholeFileOpeners for CliOpeners<L> {
    type Instruments = L::Instruments;
    type Reader<'s>
        = CliWorkerReader<'s>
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
    pub(crate) skipped: SkippedDirectories,
    /// Measuring kit.
    pub(crate) kit: I,
    /// Corpus opener supplied by `crate::factory::query_ports`.
    pub(crate) open_corpus: fn(RootPath, SkippedDirectories, I) -> Co,
}

impl<I: Instruments, Co: CorpusOutboundPort> MissingContribution for CliMissingContribution<I, Co> {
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
    if <&str>::from(ryo_ql_syntax::query_source_id_text(&origin.source_id)) != ROOT_SOURCE_ID
        || !ryo_ql_syntax::sites(&origin.trace).is_empty()
    {
        OriginScope::External
    } else {
        OriginScope::Root
    }
}

/// Implements [`RefusalOutboundPort`] over any [`ValidateUseCase`], attributing refused queries to source
/// spans and preserving external module/trace origins.
#[derive(Debug)]
pub(crate) struct CliRefusal<V> {
    /// Validator asked when rule lowering refuses a query.
    validator: V,
}

impl<V> CliRefusal<V> {
    /// Wraps `validator` as a [`RefusalOutboundPort`].
    #[must_use = "pass CliRefusal into RowsPorts"]
    pub(crate) const fn new(validator: V) -> Self {
        Self { validator }
    }
}

impl<V: ValidateUseCase> RefusalOutboundPort for CliRefusal<V> {
    fn refusal(&self, query: &RyoQlQuery, hosted: &[HostedRelation]) -> Refusal {
        let root_len = <&str>::from(ryo_ql_syntax::root(query)).len();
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

/// Independent headings preflight adapter implementing [`QueryHeadingsOutboundPort`].
pub(crate) struct CliHeadings<C, L> {
    /// Shared RyoQL checker.
    pub(crate) check: C,
    /// Shared plan lowerer/judge.
    pub(crate) lower: L,
    /// Pre-computed named relation schemas across linked languages.
    pub(crate) named: Vec<NamedRelationSchema>,
}

impl<C, L> Debug for CliHeadings<C, L> {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        f.debug_struct(stringify!(CliHeadings))
            .finish_non_exhaustive()
    }
}

impl<C, L> QueryHeadingsOutboundPort for CliHeadings<C, L>
where
    C: Check,
    L: LowerServicePort,
{
    fn headings(&self, query: &RyoQlQuery) -> Result<Vec<Heading>, QueryHeadingsError> {
        let root_text: &str = ryo_ql_syntax::root(query).into();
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

/// Shares one [`MemoryOutboundPort`] between the rule budget and `FixedBudgetMemory`.
#[derive(Debug)]
pub(crate) struct SharedMemory<M>(pub(crate) Arc<M>);

impl<M> Clone for SharedMemory<M> {
    fn clone(&self) -> Self {
        Self(Arc::clone(&self.0))
    }
}

impl<M: MemoryOutboundPort> MemoryOutboundPort for SharedMemory<M> {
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
    pub(crate) inner: M,
    /// Captured budget from the single probe.
    pub(crate) captured: MemoryBytes,
}

impl<M: MemoryOutboundPort> MemoryOutboundPort for FixedBudgetMemory<M> {
    fn budget(&self) -> Result<MemoryBytes, MemoryError> {
        Ok(self.captured)
    }

    fn resident_bytes(&self) -> Result<MemoryBytes, MemoryError> {
        self.inner.resident_bytes()
    }
}
