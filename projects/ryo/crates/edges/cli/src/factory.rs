// ignore: idiomatic.arch/file-length - CLI composition root wiring downstream query, validate, engine, kernel, and compact static language adapters at the single crate factory boundary.
//! Bind startup settings and the language and presentation factories for this executable.
use crate::edge::{Edge, QueryProject, WiredEdge};
use crate::outcome::Outcome;
use crate::outcome::remedy::{Next, RemedyService, RemedyServicePort as _};
use crate::output::progress::{ProgressService, ProgressSettleGuard};
use crate::output::render::interface::RenderOutboundPort;
use crate::output::render::types::{
    CapturedBytes, DestinationService, Document, Held, InvocationOutcome, OutputMode,
};
use crate::output::{PresentationServicePort as _, ReportWriterServicePort, RowWriter};
use crate::resources;
use crate::resources::CliRunnerServicePort;
use crate::resources::query::run::connections::{
    CliHeadings, CliMissingContributionService, CliRefusal, RecipesService, SharedCheckService,
    SharedLanguageService, SharedLowerService, SharedSyntaxService,
};
use crate::resources::query::run::interface::{RunArguments, RunCommandServicePort as _};
use crate::resources::query::validate::interface::ValidateCommandServicePort;
use crate::resources::query::{QueryCommand, QueryDispatchServicePort, run, validate};
use instrumentation::{Instruments, Off};
use ryo_engine::answers::interface::AnswersServicePort;
use ryo_engine::answers::types::RowKeeping;
use ryo_engine::completeness::types::CompletenessParts;
use ryo_engine::cross_file::concepts::evaluate::types::EvaluationServices;
use ryo_engine::cross_file::concepts::framing::interface::FramingServicePort;
use ryo_engine::cross_file::concepts::population::interface::PopulationServicePort;
use ryo_engine::cross_file::concepts::population::types::{PopulationParts, ProjectSourceParts};
use ryo_engine::cross_file::concepts::project_collect::interface::ProjectCollectServicePort;
use ryo_engine::cross_file::concepts::project_writing::interface::ProjectWritingServicePort;
use ryo_engine::cross_file::concepts::readiness::interface::ReadinessServicePort;
use ryo_engine::cross_file::concepts::repeats::interface::RepeatsServicePort;
use ryo_engine::cross_file::concepts::{
    carry, framing, joined, last_reader, packing, population, project_collect, project_writing,
    readiness, repeats,
};
use ryo_engine::file_lend::interface::FileLendServicePort;
use ryo_engine::file_visit::interface::FileVisitServicePort;
use ryo_engine::file_visit::types::{FilePreparation, GroupPreparation, VocabularyResources};
use ryo_engine::rule_budget::types::BudgetCheck;
use ryo_engine::scan::concepts::{
    catalog_snapshot, crossing_origins, evaluation, fact_access, file_inputs, file_relations,
    outcomes, rule_dispatch, rule_eval, screening_pass, upfront_fill, word_projection,
};
use ryo_engine::screen::concepts::{
    clause_binding, clauses, compact, compile, cost, exact, fact_words, probe, roots, witness_run,
    word_patterns,
};
use ryo_engine::screen::interface::ScreenServicePort;
use ryo_engine::whole_file_openers::interface::WholeFileOpenersServicePort;
use ryo_language::InternServicePort;
use ryo_language::author::concepts::files;
use ryo_language::author::concepts::files::interface::FilesServicePort;
use ryo_language::author::concepts::project_context;
use ryo_language::author::concepts::project_context::interface::ProjectContextServicePort;
use ryo_language::author::concepts::symbol_table;
use ryo_language::author::concepts::symbol_table::interface::SymbolTableServicePort;
use ryo_language::author::concepts::symbol_table::types::Symbols;
use ryo_language::author::errors::FixedNamesError;
use ryo_language::author::types::{FilePath, RootPath};
use ryo_language::connection::concepts::language_port;
use ryo_language::connection::concepts::language_port::interface::LanguagePortServicePort;
use ryo_language::connection::concepts::language_port::types::LanguageNumber;
use ryo_language::connection::concepts::languages;
use ryo_language::connection::concepts::languages::types::Languages;
use ryo_language::connection::concepts::project_rows;
use ryo_language::connection::concepts::typed_reader::interface::{
    NumberedConsumerServicePort, TypedReaderServicePort, VisitServicePort,
};
use ryo_language::connection::concepts::vocabulary;
use ryo_language::connection::concepts::vocabulary::types::SkippedDirectory;
use ryo_language::connection::concepts::walk_engine::interface::{
    NumberedReaderServicePort, WalkEngineServicePort,
};
use ryo_language::connection::errors::WalkError;
use ryo_language::connection::types::{LanguageConnection, VisitRequest};
use ryo_language::project::concepts::linked::interface::LinkedServicePort;
use ryo_operators as ops;
use ryo_operators::compare::concepts::evaluation_binding::interface::EvaluationBindingServicePort;
use ryo_operators::compare::interface::CompareServicePort;
use ryo_operators::kernels::concepts::execution_binding::interface::ExecutionBindingServicePort;
use ryo_operators::kernels::concepts::execution_policies::interface::{
    DispatchPolicies, ExecutionPoliciesServicePort,
};
use ryo_operators::kernels::concepts::paired_binding::interface::PairedBindingServicePort;
use ryo_operators::kernels::concepts::scan_bindings::interface::{
    ProbePolicies, TraversalPolicies,
};
use ryo_operators::kernels::concepts::worklist_kernel::interface::WorklistKernelServicePort;
use ryo_operators::kernels::types::SelectionPolicies;
use ryo_operators::operator_catalog::concepts::{
    capture_dictionary, capture_walk, occurrence_sink, operator_bindings,
};
use ryo_operators::operator_catalog::interface::OperatorCatalogServicePort;
use ryo_operators::prefix::interface::PrefixServicePort;
use ryo_operators::prepare::concepts::prefix_compilation::interface::PrefixCompilationServicePort;
use ryo_operators::prepare::concepts::{
    demands, graph_binding, logical_program, prefix_anchors, prefix_compilation, prefix_expand,
    prefix_fields, prefix_joins, prefix_pattern_snapshot, prefix_patterns, prefix_predicates,
    prefix_probes, prefix_semijoins, prefix_snapshot, step_snapshot, stop_meta, subgraph,
};
use ryo_operators::prepare::interface::PrepareServicePort;
use ryo_operators::run::concepts::{
    node_publication, prefix_eval, prefix_match, prefix_materialize, prefix_pattern_eval,
    prefix_pattern_walk, prefix_union,
};
use ryo_operators::run::interface::RunServicePort;
use ryo_operators::scalar_bindings::interface::ScalarBindingsServicePort;
use ryo_operators::scalar_selection::interface::ScalarSelectionServicePort;
use ryo_operators::snapshot::interface::SnapshotServicePort;
use ryo_operators::worker::interface::WorkerServicePort;
use ryo_plan::expansion::concepts as ex;
use ryo_plan::expansion::interface::ExpansionParts;
use ryo_plan::lower::concepts as low;
use ryo_plan::lower::concepts::merge::interface::MergePasses;
use ryo_plan::lower::interface::{LowerServicePort, LowerStages};
use ryo_plan::lower::types::LowerParts;
use ryo_plan::partition::concepts as cut;
use ryo_plan::partition::concepts::pushdown::interface::PushdownServicePort;
use ryo_plan::partition::interface::PartitionServicePort;
use ryo_plan::passes::concepts::{axis_marks, plan_expressions, reachability, select_marks};
use ryo_plan::statement_typing::interface::StatementTypingServicePort;
use ryo_plan::typing::concepts as ty;
use ryo_programs::bind::interface::BindServicePort;
use ryo_programs::load::concepts::{admission, assembly, catalog_parse};
use ryo_programs::load::interface::LoadServicePort;
use ryo_programs::program_snapshot::interface::ProgramSnapshotServicePort;
use ryo_programs::selection::interface::SelectionServicePort as _;
use ryo_query::inbound::use_cases::query::errors::QueryError;
use ryo_query::inbound::use_cases::query::interface::QueryUseCase;
use ryo_query::inbound::use_cases::query::types::BatchQueryOutcomes;
use ryo_query::inbound::use_cases::query::types::BatchQueryRequests;
use ryo_query::inbound::use_cases::query::types::QueryKeptScopes;
use ryo_query::inbound::use_cases::query::types::{
    BatchQueryRequest, CacheSelection, ClosedWorkersLimit, CorpusSelection, MemorySelection,
    PackCacheSelection, QueryBatchReport, QueryBuildIdentity, QueryCacheKeepOutcome,
    QueryCacheSnapshot, QueryConfig, QueryCrossFileWiring, QueryDiagnostic, QueryEvaluateWiring,
    QueryHeadingsSelection, QueryReport, QueryRoundTally, QueryWiring, QueryWorkers,
    RefusalAttribution, RefusalSelection, RunReport, RunRequest, SchedulerSelection,
    SessionReportOutput, SessionReportSelection, UnclaimedFiles,
};
use ryo_relations::catalog::interface::CatalogServicePort;
use ryo_relations::description::interface::DescriptionServicePort;
use ryo_relations::description::types::{HostedRelation, KindVocabularies, RelationName};
use ryo_relations::terms::interface::{Term, TermsServicePort};
use ryo_relations::terms::types::WordTexts;
use ryo_relations::terms::types::{
    AbsenceCause, DeclaredTerm, Symbol, SymbolMeaning, UnknownReason, WordBlock, Wordness,
};
use ryo_ryoql::check::interface::CheckServicePort;
use ryo_ryoql::check::types::{
    CallBinding, CheckCatalogs, InputChecks, ModuleChecks, NamedRelationSchema,
};
use ryo_ryoql::ryo_ql_syntax::interface::RyoQlSyntaxServicePort;
use ryo_ryoql::ryo_ql_syntax::schema::RyoQlQuery;
use ryo_store::tables as store_tables;
use ryo_store::tables::concepts::packed_table::types::PackedTable;
use ryo_store::tables::concepts::store::interface::{ColumnStorage, Operations};
use ryo_store::tables::concepts::{
    answer_rows, distinct, kept_indexes, packed_population, packed_table, packed_words,
    prepared_shape, store, worker_column, worker_reader, worker_room, worker_table, worker_writer,
};
use ryo_symbols::intern::types::TextIds;
use ryo_symbols::intern::types::{Dictionary, DictionaryRestoreFault, DictionarySnapshot};
use ryo_symbols::lookup::interface::LookupServicePort;
use ryo_symbols::lookup::types::{
    DictionaryView, FrozenDictionary, TextBytes, TextCount, TextId, TextLookup,
};
use ryo_table::column_pool::interface::ColumnPoolServicePort as _;
use ryo_table::row_lookup::types::IndexSpare;
use ryo_table::table::interface::TableServicePort;
use ryo_table::table::types::{ColumnName, Count, NameText, ShapeColumn};
use ryo_table::tables::interface::TablesServicePort;
use ryo_table::tables::types::WorkerShare;
use ryo_table::worker_tables::interface::WorkerTablesServicePort;
use ryo_tree::tree_lookup::interface::TreeLookupServicePort;
use ryo_tree::trees::interface::TreesServicePort;
use ryo_validate::inbound::use_cases::validate::interface::ValidateUseCase;
use std::collections::BTreeSet;
use std::panic::AssertUnwindSafe;
use std::rc::Rc;
use std::sync::Arc;

/// Constructs the underlying `TermsService` bound to `kit`.
fn raw_terms<I>(kit: I) -> impl TermsServicePort + Clone + Send + Sync
where
    I: Instruments,
{
    ryo_relations::terms::factory::new(
        kit.clone(),
        ryo_relations::terms::collections::vocabularies::declaration_kind::factory::new(
            kit.clone(),
        ),
        ryo_relations::terms::collections::vocabularies::parameter_kind::factory::new(kit.clone()),
        ryo_relations::terms::collections::vocabularies::value_kind::factory::new(kit.clone()),
        ryo_relations::terms::collections::vocabularies::mapping_kind::factory::new(kit.clone()),
        ryo_relations::terms::collections::vocabularies::dependency_kind::factory::new(kit.clone()),
        ryo_relations::terms::collections::vocabularies::dependency_origin::factory::new(kit),
    )
}

/// Compact static wrapper over [`TermsServicePort`] keeping monomorphized symbol names bounded
/// while avoiding per-call allocations and unnecessary instrument clones on unmeasured hot paths.
#[derive(Clone, Debug)]
pub(crate) struct CliTermsService<I> {
    /// Instrumentation kit bound for measured vocabulary queries (`words_of`).
    kit: I,
    /// Pre-collected declared vocabulary terms built once at composition.
    declared: Arc<[DeclaredTerm]>,
}

impl<I> CliTermsService<I> {
    /// Constructs the compact static terms facade, collecting declared terms once.
    pub(crate) fn new(kit: I) -> Self {
        let declared: Arc<[DeclaredTerm]> = raw_terms(Off).declared_terms().collect();
        Self { kit, declared }
    }
}

impl<I> From<I> for CliTermsService<I> {
    fn from(kit: I) -> Self {
        Self::new(kit)
    }
}

impl<I: Instruments> TermsServicePort for CliTermsService<I> {
    fn symbol_meaning(&self, symbol: Symbol) -> SymbolMeaning {
        raw_terms(Off).symbol_meaning(symbol)
    }

    fn is_term(&self, symbol: Symbol) -> Wordness {
        raw_terms(Off).is_term(symbol)
    }

    fn term_symbol<T>(&self, term: T) -> Symbol
    where
        T: Term,
    {
        raw_terms(Off).term_symbol(term)
    }

    fn unknown_symbol(&self, reason: UnknownReason) -> Symbol {
        raw_terms(Off).unknown_symbol(reason)
    }

    fn declared_terms(&self) -> impl Iterator<Item = DeclaredTerm> {
        self.declared.iter().copied()
    }

    fn reason_name(&self, cause: AbsenceCause) -> NameText<'static> {
        raw_terms(Off).reason_name(cause)
    }

    fn words_of(&self, block: WordBlock) -> WordTexts {
        raw_terms(self.kit.clone()).words_of(block)
    }

    fn owner_of(&self, block: WordBlock) -> NameText<'static> {
        raw_terms(Off).owner_of(block)
    }
}

/// Constructs the underlying `InternService` bound to `kit`.
fn raw_dictionaries<I>(kit: I) -> impl InternServicePort<Instruments = I>
where
    I: Instruments,
{
    let history = ryo_symbols::history::factory::new(kit.clone());
    let lookup = ryo_symbols::lookup::factory::new(kit.clone(), history);
    ryo_symbols::factory::new(kit, lookup)
}

/// Compact static wrapper over [`InternServicePort`] keeping monomorphized symbol names bounded
/// while preserving instrumentation on measured dictionary paths (`find`, `intern`, `reserve`,
/// `intern_all`, `share`, `freeze`) and avoiding unnecessary instrument clones on unmeasured
/// read-only/local dictionary helpers.
#[derive(Clone, Debug)]
pub(crate) struct CliInternService<I>(pub(crate) I);

impl<I: Instruments> LookupServicePort for CliInternService<I> {
    fn count<'a>(&self, words: impl Into<DictionaryView<'a>>) -> TextCount {
        raw_dictionaries(Off).count(words)
    }

    fn find<'a>(&self, words: impl Into<DictionaryView<'a>>, text: TextBytes<'_>) -> TextLookup {
        raw_dictionaries(self.0.clone()).find(words, text)
    }

    fn text<'a>(&self, words: impl Into<DictionaryView<'a>>, id: TextId) -> TextBytes<'a> {
        raw_dictionaries(Off).text(words, id)
    }
}

impl<I: Instruments> InternServicePort for CliInternService<I> {
    type Instruments = I;

    fn layer(&self, base: &FrozenDictionary) -> Dictionary {
        raw_dictionaries(Off).layer(base)
    }

    fn seeded(&self, words: &FrozenDictionary) -> Dictionary {
        raw_dictionaries(Off).seeded(words)
    }

    fn base<'a>(&self, words: &'a Dictionary) -> &'a FrozenDictionary {
        raw_dictionaries(Off).base(words)
    }

    fn clear(&self, words: &mut Dictionary) {
        raw_dictionaries(Off).clear(words);
    }

    fn share(&self, words: &Dictionary) -> FrozenDictionary {
        raw_dictionaries(self.0.clone()).share(words)
    }

    fn freeze(&self, words: Dictionary) -> FrozenDictionary {
        raw_dictionaries(self.0.clone()).freeze(words)
    }

    fn intern(&self, words: &mut Dictionary, text: TextBytes<'_>) -> TextId {
        raw_dictionaries(self.0.clone()).intern(words, text)
    }

    fn reserve(&self, words: &mut Dictionary, text: TextBytes<'_>) -> TextId {
        raw_dictionaries(self.0.clone()).reserve(words, text)
    }

    fn intern_all<B, E>(
        &self,
        words: &mut Dictionary,
        input: impl IntoIterator<Item = Result<B, E>>,
        ids: &mut TextIds,
    ) -> Result<(), E>
    where
        B: AsRef<[u8]>,
    {
        raw_dictionaries(self.0.clone()).intern_all(words, input, ids)
    }

    fn snapshot_frozen(
        &self,
        words: &FrozenDictionary,
    ) -> Result<DictionarySnapshot, DictionaryRestoreFault> {
        raw_dictionaries(Off).snapshot_frozen(words)
    }

    fn restore_frozen(
        &self,
        snapshot: DictionarySnapshot,
    ) -> Result<FrozenDictionary, DictionaryRestoreFault> {
        raw_dictionaries(Off).restore_frozen(snapshot)
    }
}

/// Assembles the dictionary interning service bound to `kit`.
pub(crate) fn build_dictionaries<I>(kit: I) -> CliInternService<I>
where
    I: Instruments,
{
    CliInternService(kit)
}

/// Assembles the syntax tree service bound to `kit`.
pub(crate) fn build_trees<I>(kit: I) -> impl TreesServicePort
where
    I: Instruments,
{
    let row_keys = ryo_table::row_key::factory::new(kit.clone());
    let row_lookup = ryo_table::row_lookup::factory::new(kit.clone(), IndexSpare::default());
    let indexes = ryo_table::factory::new(kit.clone(), row_keys, row_lookup).row_lookup();
    let lookup = ryo_tree::tree_lookup::factory::new(
        kit.clone(),
        indexes,
        ryo_tree::numbering::factory::new(kit.clone()),
        ryo_tree::tree_text::factory::new(kit.clone()),
    );
    let cursor = kit.clone();
    ryo_tree::factory::new(
        kit.clone(),
        lookup.clone(),
        move || {
            ryo_tree::tree_read::factory::new(
                kit.clone(),
                ryo_tree::numbering::factory::new(kit.clone()),
                lookup.clone(),
                ryo_tree::tree_write::factory::new(kit.clone()),
            )
        },
        move || ryo_tree::locate::factory::new(cursor.clone()),
    )
}

/// Paired language connections registered once from the linked providers.
#[derive(Debug)]
pub(crate) struct Registered<I, Words, Trees, W, P> {
    /// Ordered connections shared by validation, scan and cross-file execution.
    pub(crate) languages: Languages<W, P>,
    /// Dictionary factory selected for every walk and worker.
    pub(crate) dictionaries: Words,
    /// Factory for the worker trees.
    pub(crate) trees: Trees,
    /// Instruments shared with the workers.
    pub(crate) kit: I,
}

impl<I: Clone, Words: Clone, Trees: Clone, W, P> Clone for Registered<I, Words, Trees, W, P> {
    fn clone(&self) -> Self {
        Self {
            languages: Languages(self.languages.0.clone()),
            dictionaries: self.dictionaries.clone(),
            trees: self.trees.clone(),
            kit: self.kit.clone(),
        }
    }
}

/// Directory exclusions declared by `languages` in stable order.
pub(crate) fn skipped_directories<W, P>(languages: &Languages<W, P>) -> BTreeSet<SkippedDirectory>
where
    W: WalkEngineServicePort,
{
    languages
        .0
        .iter()
        .flat_map(|language| language.as_ref().walk.skips())
        .copied()
        .collect()
}

/// Connects every linked language provider with the edge-selected `files` and `context` policies.
///
/// # Errors
///
/// Returns [`FixedNamesError`] if any linked provider declares invalid fixed vocabulary names.
pub(crate) fn connect_languages<I, F, C, Classifier, Context>(
    kit: I,
    files: F,
    context: C,
) -> Result<
    Registered<
        I,
        CliInternService<I>,
        impl TreesServicePort,
        impl WalkEngineServicePort + 'static,
        impl LinkedServicePort + 'static,
    >,
    FixedNamesError,
>
where
    I: Instruments,
    F: Fn(I) -> Classifier + Clone + Send + Sync + 'static,
    C: Fn(I) -> Context + Clone + Send + Sync + 'static,
    Classifier: FilesServicePort + Send + Sync + 'static,
    Context: ProjectContextServicePort + Send + Sync + 'static,
{
    let words = build_dictionaries(kit.clone());
    let tree_svc = build_trees(kit.clone());
    let languages = crate::languages::register::<
        I,
        F,
        C,
        Classifier,
        Context,
        CliInternService<I>,
        _,
        CliTermsService<I>,
    >(
        &kit,
        files,
        context,
        &tree_svc,
        Some(&words),
        build_dictionaries,
    )?;
    Ok(Registered {
        languages,
        dictionaries: words,
        trees: tree_svc,
        kit,
    })
}

/// Connects every linked provider with an independent dictionary per provider for isolation proofs.
#[cfg(test)]
pub(crate) fn connect_languages_fresh<I, F, C, Classifier, Context>(
    kit: I,
    files: F,
    context: C,
) -> Result<
    Registered<
        I,
        CliInternService<I>,
        impl TreesServicePort,
        impl WalkEngineServicePort + 'static,
        impl LinkedServicePort + 'static,
    >,
    FixedNamesError,
>
where
    I: Instruments,
    F: Fn(I) -> Classifier + Clone + Send + Sync + 'static,
    C: Fn(I) -> Context + Clone + Send + Sync + 'static,
    Classifier: FilesServicePort + Send + Sync + 'static,
    Context: ProjectContextServicePort + Send + Sync + 'static,
{
    let words = build_dictionaries(kit.clone());
    let tree_svc = build_trees(kit.clone());
    let languages = crate::languages::register::<
        I,
        F,
        C,
        Classifier,
        Context,
        CliInternService<I>,
        _,
        CliTermsService<I>,
    >(&kit, files, context, &tree_svc, None, build_dictionaries)?;
    Ok(Registered {
        languages,
        dictionaries: words,
        trees: tree_svc,
        kit,
    })
}

/// Builds a [`WiredEdge`] from startup settings, registered languages, and a selected render adapter.
#[must_use = "pass WiredEdge to dispatch_query or query commands"]
pub(crate) fn build_edge<I, R, Words, Trees, W, P>(
    start: RootPath,
    machine: QueryWorkers,
    registered: Registered<I, Words, Trees, W, P>,
    render: R,
) -> WiredEdge<I, R, Words, Trees, W, P>
where
    I: Instruments,
    R: RenderOutboundPort,
    Words: InternServicePort<Instruments = I>,
    Trees: TreesServicePort,
    W: WalkEngineServicePort,
{
    let skipped: Vec<FilePath> = skipped_directories(&registered.languages)
        .into_iter()
        .map(|key| FilePath::from(String::from(<&'static str>::from(key))))
        .collect();
    WiredEdge {
        render,
        kit: registered.kit.clone(),
        project: QueryProject {
            start,
            skipped,
            machine,
            languages: registered.languages,
            dictionaries: registered.dictionaries,
            trees: registered.trees,
            kit: registered.kit,
        },
    }
}

/// Connects registered language providers and executes one parsed `query` command per invocation.
struct QueryDispatchService<I, Connect> {
    /// Recorder shared across render and query execution.
    kit: I,
    /// Machine worker budget read once at startup.
    machine: QueryWorkers,
    /// Deferred language connection factory.
    connect: Connect,
}

impl<I: Instruments, Connect> QueryDispatchService<I, Connect> {
    /// Binds startup instrumentation, worker budget, and language connection factory.
    const fn new(kit: I, machine: QueryWorkers, connect: Connect) -> Self {
        Self {
            kit,
            machine,
            connect,
        }
    }
}

impl<I, Connect, Words, Trees, W, P> QueryDispatchServicePort for QueryDispatchService<I, Connect>
where
    I: Instruments,
    Connect: Fn() -> Result<Registered<I, Words, Trees, W, P>, FixedNamesError>,
    Words: InternServicePort<Instruments = I> + 'static,
    Trees: TreesServicePort + 'static,
    W: WalkEngineServicePort + 'static,
    P: LinkedServicePort + 'static,
{
    fn run(&self, edge: Edge, command: QueryCommand) -> InvocationOutcome {
        let slot = ProgressService::default();
        let captured = (edge.mode == OutputMode::Capture).then(Held::default);
        let destination = captured
            .as_ref()
            .map_or(DestinationService::Console, |held| {
                DestinationService::Captured(held.clone())
            });
        let render = crate::output::render::factory::render(
            edge.format,
            slot.clone(),
            destination,
            self.kit.clone(),
        );
        let outcome = match std::panic::catch_unwind(AssertUnwindSafe(|| {
            let _settle = ProgressSettleGuard::new(slot.clone());
            let _guard = render.install_progress();
            match (self.connect)() {
                Ok(registered) => {
                    let wired = build_edge(edge.start, self.machine, registered, render);
                    dispatch_query(wired, command)
                }
                Err(error) => {
                    let remedy = RemedyService {
                        next: Next::from(&error),
                    };
                    render.fail(&error, remedy.next(), Outcome::Error)
                }
            }
        })) {
            Ok(outcome) => outcome,
            Err(_) => Outcome::Error,
        };
        let captured = CapturedBytes::new(captured.map_or_else(Vec::new, |held| held.take()));
        InvocationOutcome { outcome, captured }
    }
}

/// Builds the query dispatcher binding a custom language connector for runner proofs.
pub(crate) fn query_dispatcher_with<I, Connect, Words, Trees, W, P>(
    kit: I,
    machine: QueryWorkers,
    connect: Connect,
) -> impl QueryDispatchServicePort
where
    I: Instruments,
    Connect: Fn() -> Result<Registered<I, Words, Trees, W, P>, FixedNamesError>,
    Words: InternServicePort<Instruments = I> + 'static,
    Trees: TreesServicePort + 'static,
    W: WalkEngineServicePort + 'static,
    P: LinkedServicePort + 'static,
{
    QueryDispatchService::new(kit, machine, connect)
}

/// Construct a reusable runner with the process directory, worker budget and caller’s recorder.
/// Parsing happens before language connection, so help and usage errors need no project services.
#[must_use = "run a command with the constructed runner"]
pub fn new<I>(here: RootPath, machine: QueryWorkers, kit: I) -> impl CliRunnerServicePort
where
    I: Instruments,
{
    let connect_kit = kit.clone();
    let dispatch = query_dispatcher_with(kit.clone(), machine, move || {
        connect_languages(
            connect_kit.clone(),
            files::factory::new,
            project_context::factory::new,
        )
    });
    resources::factory::new(kit, here, dispatch)
}

/// Select only the operation that the parsed command requested.
pub(crate) fn dispatch_query<I, R, Words, Trees, W, P>(
    edge: WiredEdge<I, R, Words, Trees, W, P>,
    command: QueryCommand,
) -> Outcome
where
    I: Instruments,
    R: RenderOutboundPort,
    Words: InternServicePort<Instruments = I> + 'static,
    Trees: TreesServicePort + 'static,
    W: WalkEngineServicePort + 'static,
    P: LinkedServicePort + 'static,
{
    match command {
        QueryCommand::Run(arguments) => run_query(edge, arguments),
        QueryCommand::Validate(arguments) => {
            validation(edge.project.languages, edge.kit, edge.render).run(arguments)
        }
    }
}

/// Bind the command so it rejects blank text before opening workers.
pub(crate) fn run_query<I, R, Words, Trees, W, P>(
    edge: WiredEdge<I, R, Words, Trees, W, P>,
    arguments: RunArguments,
) -> Outcome
where
    I: Instruments,
    R: RenderOutboundPort,
    Words: InternServicePort<Instruments = I> + 'static,
    Trees: TreesServicePort + 'static,
    W: WalkEngineServicePort + 'static,
    P: LinkedServicePort + 'static,
{
    let options = arguments.select();
    let start = edge.project.start.clone();
    let operation = CliRowsUseCaseImpl {
        project: edge.project,
        memory: options.memory,
    };
    run::composition::build(
        operation,
        report_writer(edge.render.document(), edge.kit.clone()),
        edge.render,
        start,
        edge.kit,
    )
    .run(options.input)
}

/// Open workers only once the command has accepted the query text.
struct CliRowsUseCaseImpl<I, Words, Trees, W, P> {
    /// Registered providers and process settings.
    project: QueryProject<I, Words, Trees, W, P>,
    /// Memory ceiling chosen by the caller.
    memory: MemorySelection,
}

impl<I, Words, Trees, W, P> QueryUseCase for CliRowsUseCaseImpl<I, Words, Trees, W, P>
where
    I: Instruments,
    Words: InternServicePort<Instruments = I> + 'static,
    Trees: TreesServicePort + 'static,
    W: WalkEngineServicePort + 'static,
    P: LinkedServicePort + 'static,
{
    fn query(&self, request: BatchQueryRequest) -> Result<QueryReport, QueryError> {
        rows(&self.project, self.memory.clone())?.query(request)
    }

    fn query_batch(&self, requests: BatchQueryRequests) -> BatchQueryOutcomes<QueryError> {
        match rows(&self.project, self.memory.clone()) {
            Ok(use_case) => use_case.query_batch(requests),
            Err(error) => {
                BatchQueryOutcomes(requests.0.into_iter().map(|_| Err(error.clone())).collect())
            }
        }
    }

    fn rows(&self, request: RunRequest) -> Result<RunReport, QueryError> {
        rows(&self.project, self.memory.clone())?.rows(request)
    }

    fn check_budget(&self) -> Result<BudgetCheck, QueryError> {
        rows(&self.project, self.memory.clone())?.check_budget()
    }

    fn session_report(&self) -> SessionReportOutput {
        SessionReportOutput::Absent
    }

    fn query_batch_with_tally(&self, requests: BatchQueryRequests) -> QueryBatchReport<QueryError> {
        match rows(&self.project, self.memory.clone()) {
            Ok(use_case) => use_case.query_batch_with_tally(requests),
            Err(error) => QueryBatchReport {
                results: requests.into_iter().map(|_| Err(error.clone())).collect(),
                round_tally: QueryRoundTally::default(),
            },
        }
    }

    fn cache_read(&self) -> Result<QueryCacheSnapshot, QueryError> {
        rows(&self.project, self.memory.clone())?.cache_read()
    }

    fn cache_keep(&self, scopes: QueryKeptScopes) -> Result<QueryCacheKeepOutcome, QueryError> {
        rows(&self.project, self.memory.clone())?.cache_keep(scopes)
    }

    fn cache_build_identity(&self) -> Result<QueryBuildIdentity, QueryError> {
        rows(&self.project, self.memory.clone())?.cache_build_identity()
    }

    fn verify_scheduler(&self) -> Result<(), QueryError> {
        rows(&self.project, self.memory.clone())?.verify_scheduler()
    }
}

/// Static visit session bridging [`NumberedReaderServicePort::Session`] onto [`VisitServicePort`].
struct CliWorkerVisitSessionReader<'a, 's, W, C>
where
    's: 'a,
    W: WalkEngineServicePort + 's,
    C: NumberedConsumerServicePort + 'a,
{
    /// Opened per-language visit session when the language ordinal is in range.
    inner: Option<<W::Reader<'s> as NumberedReaderServicePort>::Session<'a, C>>,
}

impl<'a, 's, W, C> From<(&'a mut CliWorkerReader<'s, W>, &'a mut C)>
    for CliWorkerVisitSessionReader<'a, 's, W, C>
where
    's: 'a,
    W: WalkEngineServicePort + 's,
    C: NumberedConsumerServicePort + 'a,
{
    fn from((reader, consumer): (&'a mut CliWorkerReader<'s, W>, &'a mut C)) -> Self {
        Self {
            inner: reader.inner.as_mut().map(|inner| {
                <W::Reader<'s> as NumberedReaderServicePort>::Session::from((inner, consumer))
            }),
        }
    }
}

impl<'a, 's, W, C> VisitServicePort for CliWorkerVisitSessionReader<'a, 's, W, C>
where
    's: 'a,
    W: WalkEngineServicePort + 's,
    C: NumberedConsumerServicePort + 'a,
{
    fn visit(&mut self, visit: VisitRequest<'_>, symbols: &mut Symbols) -> Result<(), WalkError> {
        let Some(session) = self.inner.as_mut() else {
            return Err(WalkError::Unsupported);
        };
        session.visit(visit, symbols)
    }
}

/// Retained per-worker language reader bridging static [`WalkEngineServicePort::Reader`] onto [`TypedReaderServicePort`].
struct CliWorkerReader<'s, W: WalkEngineServicePort + 's> {
    /// Opened per-language reader reused across every file scanned by this worker.
    inner: Option<W::Reader<'s>>,
}

impl<'s, W: WalkEngineServicePort + 's> TypedReaderServicePort for CliWorkerReader<'s, W> {
    fn release_tree(&mut self) {
        if let Some(reader) = self.inner.as_mut() {
            reader.release_tree();
        }
    }

    type Session<'a, C>
        = CliWorkerVisitSessionReader<'a, 's, W, C>
    where
        Self: 'a,
        C: NumberedConsumerServicePort + 'a;
}

/// Opener registry indexing the registered language connections by [`LanguageNumber`].
#[derive(Clone, Debug)]
struct CliOpenersService<L> {
    /// Registered connections in provider order, matching the language port.
    registered: Arc<L>,
}

impl<L: LanguagePortServicePort> WholeFileOpenersServicePort for CliOpenersService<L> {
    type Instruments = L::Instruments;
    type Reader<'s>
        = CliWorkerReader<'s, L::Walk>
    where
        Self: 's;

    fn open(&self, number: LanguageNumber) -> Self::Reader<'_> {
        let index = usize::try_from(u32::from(number)).unwrap_or(usize::MAX);
        CliWorkerReader {
            inner: self
                .registered
                .connections()
                .get(index)
                .map(|connection| connection.as_ref().walk.open()),
        }
    }
}

/// Constructs per-worker project relation writers without capturing `rows` generics.
fn make_project_writing<L, St, Cat, Syms, Words, I>(
    parts: &ProjectSourceParts<L, St, Cat, Syms, Words>,
    kit: I,
) -> impl ProjectWritingServicePort<Kit = I> + use<L, St, Cat, Syms, Words, I>
where
    I: Instruments,
    Cat: CatalogServicePort + Send + Sync + 'static,
    Syms: SymbolTableServicePort + Send + Sync + 'static,
    Words: InternServicePort<Instruments = I>,
{
    project_writing::factory::new(
        Arc::clone(&parts.catalog),
        Arc::clone(&parts.symbols),
        parts.dictionaries.clone(),
        kit,
    )
}

/// Builds a framing service bound strictly to its own dependencies.
fn build_framing<Cat, Ops, Words, T, I>(
    cat: Arc<Cat>,
    ops_catalog: Arc<Ops>,
    words: Words,
    table: T,
    kit: I,
) -> impl FramingServicePort<I>
where
    I: Instruments,
    Cat: CatalogServicePort + Send + Sync + 'static,
    Ops: OperatorCatalogServicePort + Send + Sync + 'static,
    Words: InternServicePort<Instruments = I>,
    T: TableServicePort + Clone + Send + Sync + 'static,
{
    framing::factory::new(
        Arc::clone(&cat),
        joined::factory::new(Arc::clone(&cat), words.clone(), kit.clone()),
        readiness::factory::new(cat, ops_catalog, kit.clone()),
        last_reader::factory::new(kit.clone()),
        file_relations::factory::new(words, table, kit.clone()),
        kit,
    )
}

/// Builds a completeness runner closure without capturing language-connection generics.
fn bind_completeness_runner<S, P, W, I, R>(
    prefix: P,
    words: W,
    kit: I,
    make: fn(S, P, W, I) -> R,
) -> impl Fn(S) -> R + Send + Sync + 'static
where
    S: 'static,
    P: Clone + Send + Sync + 'static,
    W: Clone + Send + Sync + 'static,
    I: Clone + Send + Sync + 'static,
    R: 'static,
{
    move |store| make(store, prefix.clone(), words.clone(), kit.clone())
}

/// Builds the refusal callback closure without capturing unrelated workflow generics.
fn make_refusal_callback<V>(
    explainer: CliRefusal<V>,
) -> impl Fn(&RyoQlQuery, &[HostedRelation]) -> RefusalAttribution + Send + Sync + 'static
where
    V: ValidateUseCase + Send + Sync + 'static,
{
    move |query: &RyoQlQuery, hosted: &[HostedRelation]| explainer.explain(query, hosted)
}

/// Builds the headings callback closure without capturing language-connection generics.
fn make_headings_callback<C, Lo>(
    headings: CliHeadings<C, Lo>,
) -> impl Fn(&RyoQlQuery) -> Result<Vec<ColumnName>, QueryDiagnostic> + Send + Sync + 'static
where
    C: CheckServicePort + Send + Sync + 'static,
    Lo: LowerServicePort + Send + Sync + 'static,
{
    move |query: &RyoQlQuery| headings.resolve(query)
}

/// Builds the pure-data [`QueryConfig`] for a CLI `query run` invocation.
pub(crate) fn query_config<I, Words, Trees, W, P>(
    edge: &QueryProject<I, Words, Trees, W, P>,
    memory: MemorySelection,
) -> QueryConfig {
    QueryConfig {
        cache: CacheSelection::Discard,
        corpus: CorpusSelection::Disk {
            root: edge.start.clone(),
            beside: Vec::new(),
            skipped_directories: edge.skipped.clone(),
        },
        pack_cache: PackCacheSelection::Disabled,
        memory,
        scheduler: SchedulerSelection::Rayon(QueryWorkers::from(
            u32::from(edge.machine).max(1_u32),
        )),
        closed_workers: ClosedWorkersLimit::SchedulerWidth,
        session_report: SessionReportSelection::Off,
        row_keeping: RowKeeping::OnePerKey,
        unclaimed: UnclaimedFiles::Report,
    }
}

/// Assembles the [`BindServicePort`] for per-file rule binding.
fn build_binder<I, Lo, Words>(lower_svc: Lo, words: Words, kit: I) -> impl BindServicePort
where
    I: Instruments,
    Lo: LowerServicePort,
    Words: InternServicePort<Instruments = I>,
{
    ryo_programs::bind::factory::new(
        lower_svc,
        logical_program::factory::new(kit.clone()),
        build_prepare(words.clone(), kit.clone()),
        ryo_programs::bind::concepts::classification::factory::new(
            build_catalog(kit.clone()),
            words.clone(),
            kit.clone(),
        ),
        ryo_programs::bind::concepts::binding_merge::factory::new(kit.clone()),
        words,
        kit,
    )
}

/// Paired project-collection and population services built for `rows`.
struct ProjectSources<C, P> {
    /// Collects closed-project manifest contributions.
    collect: C,
    /// Populates cross-file project relation tables.
    population: P,
}

/// Paired file-visit and file-lend services built for `rows`.
struct VisitAndLend<V, L> {
    /// Visits source files and fills per-file tables.
    visit: V,
    /// Lends per-file evaluation sessions.
    lend: L,
}

/// Assembles the [`ProjectCollectServicePort`] and [`PopulationServicePort`] pair for cross-file queries.
fn build_project_sources<L, St, Cat, Words, I>(
    language: &L,
    stores: &Arc<St>,
    cat: &Arc<Cat>,
    words: &Words,
    kit: &I,
) -> ProjectSources<
    impl ProjectCollectServicePort<Kit = I> + use<L, St, Cat, Words, I>,
    impl PopulationServicePort<Instruments = I> + Send + Sync + use<L, St, Cat, Words, I>,
>
where
    L: LanguagePortServicePort<Instruments = I> + Clone + 'static,
    St: TablesServicePort + Send + Sync + 'static,
    Cat: CatalogServicePort + Send + Sync + 'static,
    Words: InternServicePort<Instruments = I> + 'static,
    I: Instruments,
{
    let syms = Arc::new(build_symbol_table(kit.clone()));
    let writers = project_writing::factory::new(
        Arc::clone(cat),
        Arc::clone(&syms),
        words.clone(),
        kit.clone(),
    );
    let project_collect_svc = project_collect::factory::new(
        Arc::new(language.clone()),
        CliMissingContributionService,
        kit.clone(),
        words.clone(),
        writers,
        cat.form(),
    );
    let population_svc = population::factory::new(
        PopulationParts {
            description: build_description(kit.clone()),
            projector: cat.form(),
            sources: ProjectSourceParts {
                language: Arc::new(language.clone()),
                stores: Arc::clone(stores),
                catalog: Arc::clone(cat),
                symbols: syms,
                dictionaries: words.clone(),
            },
        },
        make_project_writing,
        kit.clone(),
    );
    ProjectSources {
        collect: project_collect_svc,
        population: population_svc,
    }
}

/// Builds the custom refusal callback selection bound to shared frontend services.
fn build_refusal_selection<C, Lo, L, I>(
    check_svc: C,
    lower_svc: Lo,
    language: L,
    kit: I,
) -> RefusalSelection<
    impl Fn(&RyoQlQuery, &[HostedRelation]) -> RefusalAttribution + Send + Sync + 'static,
>
where
    C: CheckServicePort + Send + Sync + 'static,
    Lo: LowerServicePort + Send + Sync + 'static,
    L: LanguagePortServicePort<Instruments = I> + Send + Sync + 'static,
    I: Instruments,
{
    let validator = ryo_validate::factory::new(check_svc, lower_svc, language, kit);
    RefusalSelection::Custom(make_refusal_callback(CliRefusal::new(validator)))
}

/// Builds the custom headings callback selection bound to shared frontend services.
fn build_headings_selection<C, Lo>(
    check: C,
    lower: Lo,
    named: Vec<NamedRelationSchema>,
    kinds: KindVocabularies,
) -> QueryHeadingsSelection<
    impl Fn(&RyoQlQuery) -> Result<Vec<ColumnName>, QueryDiagnostic> + Send + Sync + 'static,
>
where
    C: CheckServicePort + Send + Sync + 'static,
    Lo: LowerServicePort + Send + Sync + 'static,
{
    QueryHeadingsSelection::Custom(make_headings_callback(CliHeadings {
        check,
        lower,
        named,
        kinds,
    }))
}

/// Builds the shared evaluation services bundle for `QueryEvaluateWiring`.
fn build_evaluation_services<St, Cat, Ops, Words, T, I>(
    stores: Arc<St>,
    cat: &Arc<Cat>,
    ops_catalog: &Arc<Ops>,
    words: Words,
    table: T,
    kit: I,
) -> EvaluationServices<
    St,
    impl FramingServicePort<I> + use<St, Cat, Ops, Words, T, I>,
    impl ReadinessServicePort + use<St, Cat, Ops, Words, T, I>,
    impl RepeatsServicePort + use<St, Cat, Ops, Words, T, I>,
    impl AnswersServicePort + use<St, Cat, Ops, Words, T, I>,
>
where
    St: TablesServicePort + Send + Sync + 'static,
    Cat: CatalogServicePort + Send + Sync + 'static,
    Ops: OperatorCatalogServicePort + Send + Sync + 'static,
    Words: InternServicePort<Instruments = I>,
    T: TableServicePort + Clone + Send + Sync + 'static,
    I: Instruments,
{
    EvaluationServices {
        stores,
        answers: ryo_engine::answers::factory::new(kit.clone()),
        framing: build_framing(
            Arc::clone(cat),
            Arc::clone(ops_catalog),
            words,
            table,
            kit.clone(),
        ),
        readiness: readiness::factory::new(Arc::clone(cat), Arc::clone(ops_catalog), kit.clone()),
        repeats: repeats::factory::new(Arc::clone(cat), kit),
    }
}

/// Wire the unified query workflow using the supplied project and memory selection.
pub(crate) fn rows<I, Words, Trees, W, P>(
    edge: &QueryProject<I, Words, Trees, W, P>,
    memory: MemorySelection,
) -> Result<impl QueryUseCase + use<I, Words, Trees, W, P>, QueryError>
where
    I: Instruments,
    Words: InternServicePort<Instruments = I> + 'static,
    Trees: TreesServicePort + 'static,
    W: WalkEngineServicePort + 'static,
    P: LinkedServicePort + 'static,
{
    let kit = edge.kit.clone();
    let named = collect_named_declarations(&edge.languages.0)?;
    let language = SharedLanguageService(Arc::new(build_language_port(
        Languages(edge.languages.0.clone()),
        kit.clone(),
    )));
    let syntax_svc = SharedSyntaxService(Arc::new(syntax(kit.clone())));
    let lower_svc = SharedLowerService(Arc::new(build_lower(kit.clone())));
    let check_svc = SharedCheckService(Arc::new(build_checker(syntax_svc.clone(), kit.clone())));
    let refusal_selection = build_refusal_selection(
        check_svc.clone(),
        lower_svc.clone(),
        language.clone(),
        kit.clone(),
    );
    let kinds = language.kind_vocabularies();
    let headings_selection = build_headings_selection(check_svc, lower_svc.clone(), named, kinds);
    let words = edge.dictionaries.clone();
    let tree_svc = edge.trees.clone();
    let table = build_table(kit.clone());
    let stores = Arc::new(build_stores(table.clone(), kit.clone()));
    let load_svc = build_load(
        syntax_svc,
        lower_svc.clone(),
        build_prepare(words.clone(), kit.clone()),
        words.clone(),
        kit.clone(),
    );
    let binder = build_binder(lower_svc, words.clone(), kit.clone());
    let prefix = build_worker(kit.clone(), tree_svc.lookup().clone()).prefix();
    let visit_and_lend = build_visit_and_lend(
        stores.as_ref().clone(),
        binder,
        &words,
        table.clone(),
        &tree_svc,
        prefix.clone(),
        kit.clone(),
    );
    let cat = Arc::new(build_catalog(kit.clone()));
    let project_sources = build_project_sources(&language, &stores, &cat, &words, &kit);
    let ops_catalog = Arc::new(build_operators(kit.clone()));
    let evaluate = QueryEvaluateWiring {
        services: build_evaluation_services(
            Arc::clone(&stores),
            &cat,
            &ops_catalog,
            words.clone(),
            table.clone(),
            kit.clone(),
        ),
        completeness: CompletenessParts {
            runner: bind_completeness_runner(prefix, words.clone(), kit.clone(), build_runner),
            operators: Arc::clone(&ops_catalog),
            classifier: ryo_engine::completeness::factory::new(kit.clone()),
        },
        locate: tree_svc.locate(),
        trees: tree_svc,
    };
    let cross_file = QueryCrossFileWiring {
        stores,
        carry: carry::factory::new(
            kit.clone(),
            words.clone(),
            packing::factory::new(kit.clone()),
        ),
        project_collect: project_sources.collect,
        framing: build_framing(cat, ops_catalog, words.clone(), table, kit.clone()),
        last_reader: last_reader::factory::new(kit.clone()),
    };
    let snapshots = build_program_snapshots(words.clone(), kit.clone());
    let wiring = QueryWiring {
        visit: visit_and_lend.visit,
        lend: visit_and_lend.lend,
        openers: CliOpenersService {
            registered: Arc::clone(&language.0),
        },
        population: project_sources.population,
        dictionaries: words,
        language,
        load: load_svc,
        snapshots,
    };
    let config = query_config(edge, memory);
    Ok(ryo_query::factory::new(
        wiring,
        cross_file,
        evaluate,
        config,
        refusal_selection,
        headings_selection,
        kit,
    ))
}

/// Bind query serialization to this invocation's framing, cell codec and instruments.
pub(crate) fn report_writer<I>(document: Document, kit: I) -> impl ReportWriterServicePort
where
    I: Instruments,
{
    RowWriter::new(
        ryo_relations::cells::factory::new(kit.clone()),
        document,
        kit,
    )
}

/// Bind the selected languages and render adapter to a standalone validation command.
pub(crate) fn validation<I, W, P>(
    languages: Languages<W, P>,
    kit: I,
    output: impl RenderOutboundPort,
) -> impl ValidateCommandServicePort
where
    I: Instruments,
    W: WalkEngineServicePort + 'static,
    P: LinkedServicePort + 'static,
{
    let operators = build_operators(kit.clone());
    let check = build_checker(syntax(kit.clone()), kit.clone());
    let lower = build_lower(kit.clone());
    let language = build_language_port(languages, kit.clone());
    let validator = ryo_validate::factory::new(check, lower, language, kit.clone());
    validate::composition::build(validator, operators, kit, output)
}

/// Bind the run command's document reader to its recorder.
pub(crate) fn syntax<I>(kit: I) -> impl RyoQlSyntaxServicePort
where
    I: Instruments,
{
    let grammar = ryo_ryoql::program_text::factory::new(
        ryo_ryoql::program_line::factory::new(
            ryo_ryoql::query_syntax::factory::new(
                ryo_ryoql::query_tokens::factory::new(kit.clone()),
                kit.clone(),
            ),
            ryo_ryoql::query_tokens::factory::new(kit.clone()),
            kit.clone(),
        ),
        ryo_ryoql::program::factory::new(kit.clone()),
        kit.clone(),
    );
    ryo_ryoql::ryo_ql_syntax::factory::new(grammar, kit)
}

/// Pre-computes deduplicated named relation schemas across all linked languages.
fn collect_named_declarations<W, P>(
    connections: &[LanguageConnection<W, P>],
) -> Result<Vec<NamedRelationSchema>, QueryError>
where
    W: WalkEngineServicePort,
{
    let mut declared: Vec<NamedRelationSchema> = Vec::new();
    for connection in connections {
        for rel in connection.as_ref().walk.named_declarations() {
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
                    return Err(QueryError::Query {
                        reason: format!(
                            "conflicting named relation `{}` declared with different columns",
                            name.as_ref()
                        ),
                    });
                }
                continue;
            }
            declared.push(NamedRelationSchema { name, columns });
        }
    }
    Ok(declared)
}

/// Composes the linked [`LanguagePortServicePort`] from registered languages and `kit`.
pub(crate) fn build_language_port<W, P, I>(
    linked: Languages<W, P>,
    kit: I,
) -> impl LanguagePortServicePort<Walk = W, Project = P, Instruments = I>
where
    W: WalkEngineServicePort,
    P: LinkedServicePort,
    I: Instruments,
{
    let registry =
        languages::factory::new(linked, vocabulary::factory::new(kit.clone()), kit.clone());
    language_port::factory::new(registry, project_rows::factory::new(kit.clone()), kit)
}

/// Assembles the relation vocabulary terms service bound to `kit`.
fn build_terms<I>(kit: I) -> impl TermsServicePort + Send + Sync + Clone
where
    I: Instruments,
{
    CliTermsService::new(kit)
}

/// Assembles the relation description service bound to `kit`.
fn build_description<I>(kit: I) -> impl DescriptionServicePort + Send + Sync + Clone
where
    I: Instruments,
{
    ryo_relations::description::factory::new(kit)
}

/// Assembles the relation catalog service bound to `kit`.
fn build_catalog<I>(kit: I) -> impl CatalogServicePort + Send + Sync
where
    I: Instruments,
{
    let desc = build_description(kit.clone());
    let vocab = build_terms(kit.clone());
    let cells = ryo_relations::cells::factory::new(kit.clone());
    let writer = ryo_relations::row_writer::factory::new(kit.clone());
    let form = ryo_relations::form::factory::new(cells.clone(), writer.clone(), kit.clone());
    ryo_relations::factory::new(desc, vocab, cells, writer, form, kit)
}

/// Assembles the language symbol table service bound to `kit`.
fn build_symbol_table<I>(kit: I) -> impl SymbolTableServicePort + Send + Sync + Clone
where
    I: Instruments,
{
    symbol_table::factory::new(build_terms(kit.clone()), kit)
}

/// Assembles the row table service bound to `kit`.
fn build_table<I>(kit: I) -> impl TableServicePort
where
    I: Instruments,
{
    let keys = ryo_table::row_key::factory::new(kit.clone());
    let lookup = ryo_table::row_lookup::factory::new(kit.clone(), IndexSpare::default());
    ryo_table::factory::new(kit, keys, lookup)
}

/// Assembles the worker table store factory bound to `table` and `kit`.
fn build_stores<I>(table: impl TableServicePort, kit: I) -> impl TablesServicePort + Clone
where
    I: Instruments,
{
    let pool = ryo_column_pool::factory::new(kit.clone());
    let keys = table.clone().row_key();
    let lookup = table.clone().row_lookup();
    let instruments = kit.clone();
    let inspect_kit = kit.clone();
    let inspect = move |block: &PackedTable| {
        store_tables::concepts::packed_reader::factory::new(block, &inspect_kit)
    };
    let worker_reader_fn = inspect.clone();
    ryo_store::factory::new(
        move |share: WorkerShare| {
            let guard = pool.share(share);
            let rooms = Rc::new(worker_room::factory::new(kit.clone()));
            let storage = ColumnStorage {
                encoder: packed_words::factory::new(kit.clone()),
                receiver: packed_table::factory::new(
                    Rc::clone(&rooms),
                    worker_reader_fn.clone(),
                    kit.clone(),
                ),
                translator: table.clone(),
                share: guard,
            };
            let worker_pool = pool.for_share(&storage.share);
            let indexes = Rc::new(kept_indexes::factory::new(lookup.clone(), kit.clone()));
            let columns = worker_column::factory::new(kit.clone());
            let populations = packed_population::factory::new(
                Rc::clone(&rooms),
                Rc::clone(&indexes),
                kit.clone(),
            );
            let context = Rc::new(worker_table::factory::new(
                worker_pool,
                kit.clone(),
                rooms,
                indexes,
                columns,
                populations,
            ));
            let writers = worker_writer::factory::new(Rc::clone(&context), kit.clone());
            let distinct_svc =
                distinct::factory::new(Rc::clone(&context), keys.clone(), kit.clone());
            let answer_kit = kit.clone();
            let answers = answer_rows::factory::new(
                move |shape, capacity| {
                    let read_kit = answer_kit.clone();
                    store_tables::concepts::answer_writer::factory::new(
                        shape,
                        capacity,
                        move |decl, rows| {
                            store_tables::concepts::answer_reader::factory::new(
                                decl, rows, &read_kit,
                            )
                        },
                        &answer_kit,
                    )
                },
                kit.clone(),
            );
            let shapes = prepared_shape::factory::new(kit.clone());
            let readers = worker_reader::factory::new(kit.clone());
            store::factory::new(
                context,
                kit.clone(),
                Operations {
                    distinct: distinct_svc,
                    shapes,
                    readers,
                    writers,
                    answers,
                },
                storage,
            )
        },
        inspect,
        instruments,
    )
}

/// Assembles the operator catalog service bound to `kit`.
pub(crate) fn build_operators<I>(kit: I) -> impl OperatorCatalogServicePort + Send + Sync
where
    I: Instruments,
{
    ops::operator_catalog::factory::new(operator_bindings::factory::new(kit.clone()), kit)
}

/// Assembles the scalar comparison and glob matching service bound to `kit`.
fn build_compare<I>(
    kit: I,
) -> impl CompareServicePort
+ Send
+ Sync
+ Clone
+ EvaluationBindingServicePort
+ ScalarBindingsServicePort<Selection: ScalarSelectionServicePort + Clone + Send + Sync>
where
    I: Instruments,
{
    let items = ops::scalar_selection::factory::new(kit.clone());
    let patterns = ops::compare::concepts::glob_pattern::factory::new(kit.clone());
    let globs = ops::compare::concepts::glob_matching::factory::new(kit.clone(), patterns);
    let scalar = ops::compare::concepts::scalar_evaluation::factory::new(kit.clone(), items);
    ops::compare::factory::new(
        ops::compare::concepts::evaluation_binding::factory::new(scalar, globs, kit.clone()),
        kit,
    )
}

/// Assembles the RyoQL front-end checker bound to `syntax_svc` and `kit`.
fn build_checker<I>(syntax_svc: impl RyoQlSyntaxServicePort, kit: I) -> impl CheckServicePort
where
    I: Instruments,
{
    ryo_ryoql::check::factory::new(
        syntax_svc,
        CheckCatalogs {
            catalog: build_catalog(kit.clone()),
            operators: build_operators(kit.clone()),
            operation_shapes: ryo_ryoql::operation_shapes::factory::new(
                build_operators(kit.clone()),
                kit.clone(),
            ),
        },
        InputChecks {
            conditions: ryo_ryoql::kind_conditions::factory::new(kit.clone()),
            inputs: ryo_ryoql::observation_inputs::factory::new(kit.clone()),
            validation: ryo_ryoql::validation::factory::new(
                build_catalog(kit.clone()),
                build_operators(kit.clone()),
                kit.clone(),
            ),
        },
        ModuleChecks {
            checking: ryo_ryoql::checking::factory::new(kit.clone()),
            expanding: ryo_ryoql::expanding::factory::new(kit.clone()),
            linking: ryo_ryoql::linking::factory::new(kit.clone()),
            rooting: ryo_ryoql::rooting::factory::new(build_operators(kit.clone()), kit.clone()),
        },
        CallBinding {
            binding: ryo_ryoql::fragment_binding::factory::new(kit.clone()),
            remapping: ryo_ryoql::remapping::factory::new(kit.clone()),
        },
        kit,
    )
}

/// Assembles the syntax-prefix compiler bound to `words` and `kit`.
fn build_prefix_compiler<I, W>(words: W, kit: I) -> impl PrefixCompilationServicePort + Sync
where
    I: Instruments,
    W: InternServicePort,
{
    let fields = prefix_fields::factory::new(kit.clone());
    let predicates = prefix_predicates::factory::new(kit.clone());
    let patterns = prefix_patterns::factory::new(
        kit.clone(),
        words.clone(),
        predicates.clone(),
        fields.clone(),
    );
    let anchors = prefix_anchors::factory::new(kit.clone(), fields);
    let probes = prefix_probes::factory::new(kit.clone());
    let semijoins = prefix_semijoins::factory::new(kit.clone(), patterns.clone(), probes.clone());
    let joins = prefix_joins::factory::new(kit.clone(), patterns.clone(), semijoins.clone());
    let expand = prefix_expand::factory::new(kit.clone(), words, predicates, anchors.clone());
    prefix_compilation::factory::new(kit, patterns, anchors, probes, semijoins, joins, expand)
}

/// Assembles the operator preparation service bound to `words` and `kit`.
fn build_prepare<I>(words: impl InternServicePort, kit: I) -> impl PrepareServicePort + Send
where
    I: Instruments,
{
    let op_cat = ops::operator_catalog::factory::new(
        operator_bindings::factory::new(kit.clone()),
        kit.clone(),
    );
    let recipes = ops::kernels::concepts::recipe_binding::factory::new(
        &op_cat,
        build_compare(kit.clone()),
        ops::compare::concepts::binding::factory::new(kit.clone(), words.clone()),
        kit.clone(),
        SelectionPolicies {
            planner: ops::operator_catalog::concepts::select_execution::factory::new(kit.clone()),
            access: ops::kernels::concepts::selection_access::factory::new(kit.clone()),
        },
        ops::kernels::concepts::select_uniqueness::factory::new(kit.clone()),
    );
    ops::prepare::factory::new(
        graph_binding::factory::new(
            RecipesService(recipes),
            demands::factory::new(words.clone(), kit.clone()),
            build_catalog(kit.clone()),
            kit.clone(),
        ),
        stop_meta::factory::new(kit.clone()),
        subgraph::factory::new(kit.clone()),
        build_prefix_compiler(words, kit.clone()),
        kit,
    )
}

/// Assembles the prepared-plan snapshot codec bound to `kit`.
fn build_plan_snapshots<I>(kit: I) -> impl SnapshotServicePort + Clone + Send + Sync
where
    I: Instruments,
{
    let steps = step_snapshot::factory::new(kit.clone());
    let patterns = prefix_pattern_snapshot::factory::new(kit.clone());
    let prefixes = prefix_snapshot::factory::new(steps.clone(), patterns, kit.clone());
    ops::snapshot::factory::new(steps, prefixes, kit)
}

/// Assembles the program snapshot service bound to `words` and `kit`.
fn build_program_snapshots<I>(
    words: impl InternServicePort<Instruments = I> + 'static,
    kit: I,
) -> impl ProgramSnapshotServicePort<Instruments = I> + Send + Sync + Clone
where
    I: Instruments,
{
    let plans = build_plan_snapshots(kit.clone());
    ryo_programs::factory::new(kit.clone(), move || {
        ryo_programs::program_snapshot::factory::new(plans, words, kit)
    })
    .snapshots()
}

/// Assembles the full program loader bound to `syntax_svc`, `lower_svc`, `prepare_svc`, `words`, and `kit`.
fn build_load<I>(
    syntax_svc: impl RyoQlSyntaxServicePort + 'static,
    lower_svc: impl LowerServicePort + 'static,
    prepare_svc: impl PrepareServicePort + Send + 'static,
    words: impl InternServicePort<Instruments = I> + 'static,
    kit: I,
) -> impl LoadServicePort
where
    I: Instruments,
{
    let parse_svc = ryo_ryoql::factory::new(syntax_svc, kit.clone());
    let parser = catalog_parse::factory::new(parse_svc, kit.clone());
    let adm = admission::factory::new(build_catalog(kit.clone()), kit.clone());
    let asm = assembly::factory::new(
        lower_svc,
        logical_program::factory::new(kit.clone()),
        prepare_svc,
        build_terms(kit.clone()),
        words,
        adm,
        kit.clone(),
    );
    ryo_programs::factory::new(kit.clone(), move || {
        ryo_programs::load::factory::new(parser, asm, kit)
    })
    .loader()
}

/// Assembles statement typing bound to `kit`.
fn build_statement_typing<I>(kit: I) -> impl StatementTypingServicePort
where
    I: Instruments,
{
    let checks = || ty::checks::factory::new(kit.clone());
    let resolve = || ty::resolve::factory::new(checks(), kit.clone());
    let cond = ty::condition_typing::factory::new(checks(), kit.clone());
    let select = ty::select::factory::new(checks(), kit.clone(), resolve(), cond);
    let calls = ty::calls::factory::new(
        checks(),
        resolve(),
        kit.clone(),
        ty::graph::factory::new(checks(), resolve(), kit.clone()),
        ty::grouping::factory::new(checks(), resolve(), kit.clone()),
        ty::pattern_typing::factory::new(checks(), resolve(), kit.clone()),
        ty::reshape::factory::new(checks(), resolve(), kit.clone()),
    );
    let resolved = resolve();
    let checked = checks();
    ryo_plan::statement_typing::factory::new(resolved, kit, select, calls, checked)
}

/// Assembles partition analysis bound to `kit`.
fn build_partition<I>(kit: I) -> impl PartitionServicePort
where
    I: Instruments,
{
    let cols = || cut::columns::factory::new(kit.clone());
    let anchors = || cut::anchors::factory::new(cols(), kit.clone());
    let subtree = || cut::subtree::factory::new(cols(), kit.clone());
    let classify = cut::classify::factory::new(anchors(), cols(), subtree(), kit.clone());
    let locality = cut::locality::factory::new(anchors(), cols(), kit.clone(), subtree(), classify);
    let origin = cut::origin::factory::new(cols(), kit.clone());
    let demand = cut::partition_demand::factory::new(cols(), kit.clone(), origin);
    let filters = cut::filters::factory::new(cols(), kit.clone());
    let crossings = cut::crossings::factory::new(anchors(), kit.clone(), demand, cols(), filters);
    let col_svc = cols();
    let anchor_svc = anchors();
    ryo_plan::partition::factory::new(col_svc, kit, locality, anchor_svc, crossings)
}

/// Assembles cut-filter pushdown bound to `kit`.
fn build_pushdown<I>(kit: I) -> impl PushdownServicePort
where
    I: Instruments,
{
    let cols = || cut::columns::factory::new(kit.clone());
    let anchors = || cut::anchors::factory::new(cols(), kit.clone());
    let subtree = || cut::subtree::factory::new(cols(), kit.clone());
    let classify = cut::classify::factory::new(anchors(), cols(), subtree(), kit.clone());
    let locality = cut::locality::factory::new(anchors(), cols(), kit.clone(), subtree(), classify);
    let origin = cut::origin::factory::new(cols(), kit.clone());
    cut::pushdown::factory::new(
        ex::state::factory::new(kit.clone()),
        cols(),
        origin,
        kit,
        locality,
    )
}

/// Select the same lowering stages for execution and standalone validation.
fn build_lower<I>(kit: I) -> impl LowerServicePort
where
    I: Instruments,
{
    let normalization = low::canonical::factory::new(kit.clone());
    let split = || low::split::factory::new(ex::state::factory::new(kit.clone()), kit.clone());
    let merge = low::merge::factory::new(
        ex::state::factory::new(kit.clone()),
        MergePasses {
            bases: low::projection_bases::factory::new(build_catalog(kit.clone()), kit.clone()),
            widening: low::cse::factory::new(kit.clone(), normalization.clone()),
            interner: low::step_intern::factory::new(kit.clone(), normalization.clone()),
            projections: low::unfold::factory::new(kit.clone(), normalization.clone()),
            split: split(),
        },
        build_operators(kit.clone()),
        kit.clone(),
        normalization.clone(),
    );
    let arguments = ryo_plan::arguments::factory::new(kit.clone());
    let parsers = ryo_plan::parsers::factory::new(arguments.clone(), kit.clone());
    let text = ryo_plan::text_ops::factory::new(arguments.clone(), parsers.clone(), kit.clone());
    let calls = ryo_plan::operators::factory::new(arguments.clone(), parsers, text, kit.clone());
    let conditions = ex::select_conditions::factory::new(kit.clone());
    let scopes = ex::state::factory::new(kit.clone());
    let fragments =
        ex::fragment_statements::factory::new(kit.clone(), conditions.clone(), scopes.clone());
    let expand = ryo_plan::expansion::factory::new(
        ExpansionParts {
            relations: ex::relations::factory::new(build_catalog(kit.clone()), kit.clone()),
            pack: ex::pack::factory::new(kit.clone(), scopes.clone()),
            fragments: fragments.clone(),
            conditions: conditions.clone(),
            joins: ex::join::factory::new(kit.clone(), conditions, fragments),
            scopes,
        },
        build_operators(kit.clone()),
        arguments,
        calls,
        kit.clone(),
    );
    let sessions_kit = kit.clone();
    let sessions = ryo_plan::typing_sessions::factory::new(kit.clone(), move || {
        build_statement_typing(sessions_kit.clone())
    });
    let cat_for_typing = build_catalog(kit.clone());
    let desc_for_typing = cat_for_typing.description();
    let terms_for_typing = cat_for_typing.terms();
    let typing = ryo_plan::factory::new(
        cat_for_typing,
        desc_for_typing,
        terms_for_typing,
        sessions,
        kit.clone(),
    );
    let expressions = plan_expressions::factory::new(kit.clone());
    let analysis = reachability::factory::new(kit.clone(), expressions.clone());
    let axes = axis_marks::factory::new(kit.clone(), expressions.clone(), analysis.clone());
    let selects = select_marks::factory::new(kit.clone(), analysis);
    let passes = ryo_plan::passes::factory::new(kit.clone(), expressions, axes, selects);
    let parts = LowerParts {
        merge,
        expand,
        kind_check: ryo_plan::kind_check::factory::new(
            build_catalog(kit.clone()),
            build_compare(kit.clone()),
            kit.clone(),
        ),
        typing,
        passes,
        partition: build_partition(kit.clone()),
    };
    let stages = LowerStages {
        cut_filters: build_pushdown(kit.clone()),
        reachability: split(),
        query_packs: low::judge::factory::new(kit.clone()),
        interner: low::step_intern::factory::new(kit.clone(), normalization),
        programs: logical_program::factory::new(kit.clone()),
    };
    ryo_plan::lower::factory::new(kit, parts, stages)
}

/// Assembles the operator worker service bound to `kit` and `lookup`.
fn build_worker<I, L>(kit: I, lookup: L) -> impl WorkerServicePort
where
    I: Instruments,
    L: TreeLookupServicePort,
{
    let codec = build_plan_snapshots;
    let prefix = move |inner_kit: I| {
        let writers = ops::run::concepts::writers::factory::new(inner_kit.clone());
        let pass = prefix_match::factory::new(inner_kit.clone(), lookup);
        let walk = prefix_pattern_walk::factory::new(inner_kit.clone(), pass.clone());
        let patterns = prefix_pattern_eval::factory::new(inner_kit.clone(), pass.clone(), walk);
        let tables = prefix_materialize::factory::new(
            inner_kit.clone(),
            pass.clone(),
            patterns.clone(),
            ops::run::concepts::row_groups::factory::new(
                inner_kit.clone(),
                ops::kernels::concepts::project_output::factory::new(inner_kit.clone()),
            ),
            writers.clone(),
        );
        let unions = prefix_union::factory::new(
            inner_kit.clone(),
            patterns.clone(),
            tables.clone(),
            writers,
        );
        let scan =
            prefix_eval::factory::new(inner_kit.clone(), pass, patterns.clone(), unions.clone());
        ops::prefix::factory::new(inner_kit, scan, patterns, tables, unions)
    };
    ops::factory::new(kit, codec, prefix)
}

/// Assembles paired-column join binding policies.
fn build_paired_columns<I>(kit: I) -> impl PairedBindingServicePort + Clone + Send + Sync
where
    I: Instruments,
{
    let matcher = ops::operator_catalog::concepts::ordered_match_groups::factory::new(
        kit.clone(),
        ops::operator_catalog::concepts::ordered_match_keys::factory::new(kit.clone()),
    );
    ops::operator_catalog::concepts::paired_columns::factory::new(
        kit.clone(),
        matcher,
        ops::run::concepts::row_groups::factory::new(
            kit.clone(),
            ops::kernels::concepts::project_output::factory::new(kit.clone()),
        ),
        ops::kernels::concepts::composite_probe_binding::factory::new(kit),
    )
}

/// Assembles the recursive worklist kernel.
fn build_worklist<I>(kit: I) -> impl WorklistKernelServicePort
where
    I: Instruments,
{
    ops::kernels::concepts::worklist_kernel::factory::new(
        kit.clone(),
        ops::operator_catalog::concepts::worklist_columns::factory::new(kit.clone()),
        ops::operator_catalog::concepts::worklist_lattice::factory::new(kit.clone()),
        ops::operator_catalog::concepts::worklist_traversal::factory::new(kit),
    )
}

/// Assembles operator kernel execution policies bound to `kit` and `words`.
fn build_execution<I>(
    kit: I,
    words: impl InternServicePort,
) -> impl ExecutionPoliciesServicePort<Execution: ExecutionBindingServicePort<Kit = I>>
where
    I: Instruments,
{
    let unary = ops::kernels::concepts::unary_binding::factory::new(
        kit.clone(),
        words,
        ops::run::concepts::row_groups::factory::new(
            kit.clone(),
            ops::kernels::concepts::project_output::factory::new(kit.clone()),
        ),
        ops::kernels::concepts::graph_index_binding::factory::new(
            kit.clone(),
            ops::kernels::concepts::graph_read_binding::factory::new(kit.clone()),
        ),
        capture_dictionary::factory::new(kit.clone(), capture_walk::factory::new(kit.clone())),
        occurrence_sink::factory::new(kit.clone()),
    );
    let writers = ops::run::concepts::writers::factory::new(kit.clone());
    let paired = build_paired_columns(kit.clone());
    let axis = ops::kernels::concepts::axis::factory::new(kit.clone());
    let selection = ops::kernels::concepts::selection_scan::factory::new(
        kit.clone(),
        ops::kernels::concepts::band::factory::new(kit.clone()),
        ops::kernels::concepts::band_paths::factory::new(kit.clone()),
        ops::operator_catalog::concepts::candidate_cursor::factory::new(kit.clone()),
        ops::kernels::concepts::flat_eval::factory::new(kit.clone()),
    );
    let tables = ops::run::concepts::native_tables::factory::new(kit.clone(), writers.clone());
    ops::kernels::concepts::execution_policies::factory::new(
        kit.clone(),
        node_publication::factory::new(
            kit.clone(),
            ops::run::concepts::worker_recipe::factory::new(kit.clone(), writers.clone()),
        ),
        ops::run::concepts::inputs::factory::new(kit.clone(), tables.clone(), writers.clone()),
        ops::run::concepts::native_keyed::factory::new(kit.clone(), tables),
        DispatchPolicies {
            execution: ops::kernels::concepts::kernel_execution::factory::new(kit.clone()),
            restricted: ops::kernels::concepts::restricted::factory::new(kit.clone()),
            paths: ops::kernels::concepts::selection_paths::factory::new(kit.clone()),
            seeded: ops::kernels::concepts::seeded_projection::factory::new(kit.clone()),
            activation: ops::active_kernel::factory::new(kit.clone()),
            order: ops::kernels::concepts::select_order::factory::new(kit.clone()),
            standard: ops::kernels::concepts::execute::factory::new(
                kit.clone(),
                ops::kernels::concepts::traversal::factory::new(kit.clone()),
            ),
        },
        ops::kernels::concepts::scan_bindings::factory::new(
            kit.clone(),
            TraversalPolicies {
                ordered: ops::operator_catalog::concepts::ordered_dfs_kernel::factory::new(
                    kit.clone(),
                ),
                hierarchy: axis,
                worklist: build_worklist(kit.clone()),
            },
            unary,
            paired.clone(),
            ops::kernels::concepts::ordered_sets_binding::factory::new(
                kit.clone(),
                paired,
                writers.clone(),
                ops::operator_catalog::concepts::output_policies::factory::new(kit.clone()),
            ),
            selection,
            ProbePolicies {
                keyed: ops::kernels::concepts::keyed::factory::new(kit.clone()),
                partitions: ops::kernels::concepts::partition_binding::factory::new(
                    kit,
                    writers.clone(),
                ),
            },
        ),
        writers,
    )
}

/// Assembles an operator plan runner reusing `prefix` and shared `words`.
fn build_runner<S, I, P, W>(store: S, prefix: P, words: W, kit: I) -> impl RunServicePort<S>
where
    S: WorkerTablesServicePort,
    I: Instruments,
    P: PrefixServicePort,
    W: InternServicePort,
{
    let eval = {
        let items = ops::scalar_selection::factory::new(kit.clone());
        let patterns = ops::compare::concepts::glob_pattern::factory::new(kit.clone());
        let globs = ops::compare::concepts::glob_matching::factory::new(kit.clone(), patterns);
        let scalar = ops::compare::concepts::scalar_evaluation::factory::new(kit.clone(), items);
        ops::compare::concepts::evaluation_binding::factory::new(scalar, globs, kit.clone())
    };
    let cmp = ops::compare::factory::new(eval.clone(), kit.clone());
    let op_cat = ops::operator_catalog::factory::new(
        operator_bindings::factory::new(kit.clone()),
        kit.clone(),
    );
    let kernels = ops::kernels::factory::new(
        kit.clone(),
        ops::kernels::concepts::recipe_binding::factory::new(
            &op_cat,
            cmp,
            ops::compare::concepts::binding::factory::new(kit.clone(), words.clone()),
            kit.clone(),
            SelectionPolicies {
                planner: ops::operator_catalog::concepts::select_execution::factory::new(
                    kit.clone(),
                ),
                access: ops::kernels::concepts::selection_access::factory::new(kit.clone()),
            },
            ops::kernels::concepts::select_uniqueness::factory::new(kit.clone()),
        ),
        build_execution(kit.clone(), words),
    );
    let evaluator = node_publication::factory::new(
        kit.clone(),
        ops::run::concepts::worker_recipe::factory::new(
            kit.clone(),
            ops::run::concepts::writers::factory::new(kit.clone()),
        ),
    );
    ops::run::factory::new(
        ops::run_driver::factory::new(
            kernels,
            ops::stops::factory::new(
                ops::stops::concepts::decision::factory::new(
                    eval,
                    ops::stops::concepts::sets::factory::new(kit.clone()),
                    kit.clone(),
                ),
                prefix,
                &kit,
            ),
            evaluator,
            ops::fact_selection::factory::new(kit.clone(), ops::write_policy::factory::new),
            kit.clone(),
        ),
        ops::frame_owner::factory::new(store, kit, ops::write_policy::factory::new),
        ops::file_run::factory::new,
    )
}

/// Assembles the file screen service bound to `words` and `kit`.
fn build_screen<I>(words: impl InternServicePort<Instruments = I>, kit: I) -> impl ScreenServicePort
where
    I: Instruments,
{
    let ex_svc = exact::factory::new(
        build_catalog(kit.clone()),
        build_operators(kit.clone()),
        kit.clone(),
    );
    ryo_engine::screen::factory::new(
        cost::factory::new(compact::factory::new(kit.clone()), Count::from, kit.clone()),
        clause_binding::factory::new(words, kit.clone()),
        clauses::factory::new(kit.clone()),
        witness_run::factory::new(
            probe::factory::new(kit.clone()),
            fact_words::factory::new(
                word_patterns::factory::new(build_compare(kit.clone()), kit.clone()),
                kit.clone(),
            ),
            kit.clone(),
        ),
        compile::factory::new(
            word_patterns::factory::new(build_compare(kit.clone()), kit.clone()),
            ex_svc,
            build_description(kit.clone()),
            kit.clone(),
        ),
        roots::factory::new(kit.clone()),
        kit,
    )
}

/// Builds matching production [`FileVisitServicePort`] and [`FileLendServicePort`] collaborators.
fn build_visit_and_lend<F, B, Words, Table, Trees, Prefix, I>(
    stores: F,
    binder: B,
    words: &Words,
    tbl: Table,
    tree_svc: &Trees,
    prefix: Prefix,
    kit: I,
) -> VisitAndLend<
    impl FileVisitServicePort<F, Locate: Clone + Send + Sync>
    + use<F, B, Words, Table, Trees, Prefix, I>,
    impl FileLendServicePort<F::Store, I> + use<F, B, Words, Table, Trees, Prefix, I>,
>
where
    F: TablesServicePort + Send + Sync + 'static,
    B: BindServicePort + 'static,
    Words: InternServicePort<Instruments = I> + 'static,
    Table: TableServicePort + 'static,
    Trees: TreesServicePort,
    Prefix: PrefixServicePort + Clone + Send + Sync + 'static,
    I: Instruments,
{
    let syms = || build_symbol_table(kit.clone());
    let relations = file_relations::factory::new(words.clone(), tbl.clone(), kit.clone());
    let inputs = file_inputs::factory::new(
        relations.clone(),
        tree_svc.lookup().clone(),
        ryo_engine::demand::factory::new(kit.clone()),
        kit.clone(),
    );
    let upfront = || upfront_fill::factory::new(inputs.clone(), kit.clone());
    let projection = || word_projection::factory::new(words.clone(), kit.clone());
    let groups = GroupPreparation {
        catalog: catalog_snapshot::factory::new(build_catalog(kit.clone()), kit.clone()),
        upfront: upfront(),
        registrar: crossing_origins::factory::new(kit.clone()),
    };
    let visit = ryo_engine::file_visit::factory::new(
        FilePreparation {
            stores,
            bind: binder,
            prepare_screens: build_screen(words.clone(), kit.clone()),
        },
        tree_svc.locate(),
        groups,
        VocabularyResources {
            terms: build_terms(kit.clone()),
            dictionaries: words.clone(),
            table: tbl,
        },
        relations,
        bind_completeness_runner(prefix, words.clone(), kit.clone(), build_runner),
        kit.clone(),
    );
    let pass = screening_pass::factory::new(
        build_screen(words.clone(), kit.clone()),
        syms(),
        projection(),
        upfront(),
        kit.clone(),
    );
    let eval_upfront = upfront();
    let nodes = rule_eval::factory::new(
        ryo_engine::answers::factory::new(kit.clone()),
        ryo_engine::completeness::factory::new(kit.clone()),
        build_operators(kit.clone()),
        inputs,
        kit.clone(),
    );
    let frontiers = outcomes::factory::new(kit.clone());
    let dispatch = rule_dispatch::factory::new(
        nodes,
        frontiers,
        crossing_origins::factory::new(kit.clone()),
        kit.clone(),
    );
    let eval = evaluation::factory::new(pass, dispatch, eval_upfront, kit.clone());
    let lend = ryo_engine::file_lend::factory::new(
        eval,
        fact_access::factory::new(kit.clone()),
        syms(),
        kit,
    );
    VisitAndLend { visit, lend }
}
