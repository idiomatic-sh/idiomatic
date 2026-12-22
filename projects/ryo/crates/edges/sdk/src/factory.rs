// tastemaker-ignore[idiomatic.arch/file-length]: Cohesive SDK composition root: under sdk-crate rules src/factory.rs is the sole non-test file permitted to call downstream crate factories across relations, table, store, tree, ryoql, plan, operators, programs, engine, language, validate, and query.

//! Bind caller-selected workflows and assemble the registered SDK query services.

use crate::domain::bundle::types::{LanguageBundleServicePort, LinterCache, LinterPool};
use crate::domain::catalog::types::{
    CatalogFieldLabel, CatalogText, ColumnDescription, GrammarProduction, GrammarProductions,
    LanguageReading, LanguageSkip, LanguageSkips, LinkedLanguage, LinkedLanguages,
    OperatorDescription, OperatorField, OperatorLookup, OperatorSummaries, OperatorSummary,
    RelationDescription, RelationLookup as CatalogRelationLookup, RelationReading,
    RelationSummaries, RelationSummary,
};
use crate::domain::language::types::{WorkerFactories, WorkerNames};
use crate::query::{
    CacheAdapter, CacheEntryServicePort, LanguageRegistrations, ReportAdapter,
    ReportEntryServicePort, Validator,
};
use crate::resources::query::cache::types::{
    CacheBuild, CacheLocation, CacheSettingsSchema, CacheStoreSpec,
};
use crate::resources::query::cache::{
    composition as cache_composition, connections as cache_connections,
};
use crate::resources::query::lint::constants::{OPERATOR_SPECS, UNAVAILABLE};
use crate::resources::query::lint::interface::LintEntryServicePort;
use crate::resources::query::lint::types::{LintPoint, Linter};
use crate::resources::query::report::types::{ReportSinkSpec, RoundPolicy, SessionLineWriter};
use crate::resources::query::report::{
    composition as report_composition, connections as report_connections,
};
use crate::resources::query::run::connections::{MissingContributionService, MissingProbeMode};
use crate::resources::query::run::constants::{
    BLANK_ROOT_HEADING_MESSAGE, CELL_KIND_LABELS, EMPTY_LABEL, RELATION_SUMMARIES, ROOT_SOURCE_ID,
};
use crate::resources::query::run::errors::{RegistrationError, SchedulerError};
use crate::resources::query::run::interface::RunEntryServicePort;
use crate::resources::query::run::types::{
    self as run_types, MemoryBudget, ProviderWiring, RepositoryRowsUseCaseImpl, Runner,
    WorkerCount, WorkerPool, Workers,
};
use crate::resources::query::types::{self as query_types, DeclaredLanguage, SdkQueryUseCaseImpl};
use crate::resources::query::validate::composition as validate_composition;
use crate::resources::query::validate::constants::GRAMMAR_PRODUCTIONS;
use crate::resources::query::validate::interface::ValidateEntryServicePort;
use crate::resources::query::{lint, run};
use core::convert::Infallible;
use core::fmt::{Debug, Formatter, Result as FmtResult};
use core::marker::PhantomData;
use instrumentation::{Instruments, Off};
use ryo_engine::answers::types::RowKeeping;
use ryo_engine::completeness::types::CompletenessParts;
use ryo_engine::cross_file::concepts::evaluate::types::EvaluationServices;
use ryo_engine::cross_file::concepts::population::interface::PopulationServicePort;
use ryo_engine::cross_file::concepts::population::types::{PopulationParts, ProjectSourceParts};
use ryo_engine::cross_file::concepts::project_collect::interface::ProjectCollectServicePort;
use ryo_engine::cross_file::concepts::project_writing::interface::ProjectWritingServicePort;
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
use ryo_language::TokenDemand;
use ryo_language::author::concepts::builders::interface::BuildersServicePort;
use ryo_language::author::concepts::decoded::interface::DecodedServicePort;
use ryo_language::author::concepts::diagnostics::interface::DiagnosticsServicePort;
use ryo_language::author::concepts::element_reads::interface::ElementReadsServicePort;
use ryo_language::author::concepts::expansion_marks::interface::ExpansionMarksServicePort;
use ryo_language::author::concepts::files::interface::FilesServicePort;
use ryo_language::author::concepts::flow::interface::FlowServicePort;
use ryo_language::author::concepts::keys::interface::KeysServicePort;
use ryo_language::author::concepts::names::interface::NamesServicePort;
use ryo_language::author::concepts::project_context::interface::ProjectContextServicePort;
use ryo_language::author::concepts::shapes::interface::ShapesServicePort;
use ryo_language::author::concepts::source_trees::interface::SourceTreesServicePort;
use ryo_language::author::concepts::symbol_table::interface::SymbolTableServicePort;
use ryo_language::author::concepts::symbol_table::types::Symbols;
use ryo_language::author::concepts::targets::interface::TargetsServicePort;
use ryo_language::author::concepts::{
    builders, decoded, diagnostics, element_reads, expansion_marks, files, flow, keys, names,
    project_context, shapes, source_trees, symbol_table, targets,
};
use ryo_language::author::errors::FixedNamesError;
use ryo_language::author::types::{
    Bytes, FilePath, GivenProjectInventory, ManifestName, ObservedEntries, PrimaryFileRole,
    ProjectDependencies, ProjectEntries, SourcePath,
};
use ryo_language::connection::concepts::language_port::interface::LanguagePortServicePort;
use ryo_language::connection::concepts::language_port::types::LanguageNumber;
use ryo_language::connection::concepts::languages::interface::LanguagesServicePort as _;
use ryo_language::connection::concepts::languages::types::Languages;
use ryo_language::connection::concepts::manifest::types::{
    PerFileSupport, ProjectRequest, Resolved,
};
use ryo_language::connection::concepts::project_rows::types::ProjectFileRows;
use ryo_language::connection::concepts::source_words::types::SourceWords;
use ryo_language::connection::concepts::typed_reader::interface::{
    NumberedConsumerServicePort, TypedReaderServicePort, VisitServicePort,
};
use ryo_language::connection::concepts::vocabulary::types::{
    ParseConfigurationIdentity, SkippedDirectory, WalkVocabulary, WordForm,
};
use ryo_language::connection::concepts::walk_engine::interface::{
    NumberedReaderServicePort, WalkEngineServicePort,
};
use ryo_language::connection::concepts::walk_engine::types::OptionalCapabilities;
use ryo_language::connection::errors::{ProjectError, WalkError};
use ryo_language::connection::interface::ConnectionServicePort as _;
use ryo_language::connection::types::{
    Coverage, FileRelation, FillDemand, LanguageBuild, LanguageConnection, ProjectUse, Recognition,
    RenderSupport, VisitRequest,
};
use ryo_language::project::concepts::linked::interface::LinkedServicePort;
use ryo_language::project::interface::ProjectServicePort;
use ryo_language::project::types::{
    BaseRoles, ExpansionRoles, FlowRoles, ReaderRoles, TargetRoles, TextRoles,
};
use ryo_language::walk::concepts::numbered::schema::{CheckedVocabulary, ReaderParts};
use ryo_language::walk::concepts::registrar::interface::RegistrarServicePort;
use ryo_language::walk::concepts::walk_provider::interface::WalkProviderServicePort;
use ryo_language::walk::interface::WalkServicePort;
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
use ryo_operators::operator_catalog::types::{OperatorName, OperatorWord};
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
use ryo_operators::run::types::TextCarriage;
use ryo_operators::scalar_bindings::interface::ScalarBindingsServicePort;
use ryo_operators::scalar_selection::interface::ScalarSelectionServicePort;
use ryo_operators::snapshot::interface::SnapshotServicePort;
use ryo_operators::worker::interface::WorkerServicePort as _;
use ryo_plan::expansion::concepts as ex;
use ryo_plan::expansion::interface::ExpansionParts;
use ryo_plan::lower::concepts as low;
use ryo_plan::lower::concepts::merge::interface::MergePasses;
use ryo_plan::lower::errors::PlanError;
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
use ryo_query::inbound::use_cases::query::errors::QueryError as CoreQueryError;
use ryo_query::inbound::use_cases::query::errors::QueryError;
use ryo_query::inbound::use_cases::query::interface::QueryUseCase;
use ryo_query::inbound::use_cases::query::types::BatchQueryOutcomes;
use ryo_query::inbound::use_cases::query::types::BatchQueryRequests;
use ryo_query::inbound::use_cases::query::types::QueryKeptScopes;
use ryo_query::inbound::use_cases::query::types::{
    BatchQueryRequest, CacheSelection, ClosedWorkersLimit, CorpusSelection, EmptyHeadings,
    MemorySelection, PackCacheSelection, QueryBatchReport, QueryBuildIdentity,
    QueryCacheKeepOutcome, QueryCacheSnapshot, QueryConfig, QueryCrossFileWiring, QueryDiagnostic,
    QueryEvaluateWiring, QueryEvaluation, QueryFiles, QueryHeadingsSelection, QueryLanguages,
    QueryLocations, QueryPacks, QueryPrograms, QueryProjects, QueryReaders,
    QueryReport as CoreQueryReport, QuerySources, QueryTransfer, QueryWiring, QueryWorkers,
    QueryWorkersSetup, RefusalAttribution, RefusalSelection, RunReport as CoreRunReport,
    RunRequest as CoreRunRequest, SchedulerSelection, SessionReportOutput, SessionReportSelection,
    UnclaimedFiles,
};
use ryo_relations::catalog::interface::CatalogServicePort;
use ryo_relations::catalog::types::{Class, Expansions, NameRef, Relation, RelationLookup};
use ryo_relations::cells::interface::CellsServicePort;
use ryo_relations::cells::types::FileId;
use ryo_relations::description::interface::DescriptionServicePort;
use ryo_relations::description::types::{
    HostedRelation, KindVocabularies, LanguageName, RelationName,
};
use ryo_relations::terms::interface::{Term, TermsServicePort};
use ryo_relations::terms::types::WordTexts;
use ryo_relations::terms::types::{
    AbsenceCause, DeclaredTerm, Symbol, SymbolMeaning, UnknownName, UnknownReason, Vocabulary,
    WordBlock, Wordness,
};
use ryo_ryoql::check::errors::CheckError;
use ryo_ryoql::check::interface::CheckServicePort;
use ryo_ryoql::check::types::{
    CallBinding, CheckCatalogs, InputChecks, ModuleChecks, NamedRelationSchema,
    QueryRequest as RyoQlCheckRequest, RefusedQuery,
};
use ryo_ryoql::parse::interface::ParseServicePort;
use ryo_ryoql::program_text::interface::ProgramTextServicePort;
use ryo_ryoql::query_tokens::types::{
    Attribution, ByteOffset, QueryOrigin, QuerySpan, QueryView, RefusalMessage,
};
use ryo_ryoql::ryo_ql_syntax::interface::RyoQlSyntaxServicePort;
use ryo_ryoql::ryo_ql_syntax::schema::RyoQlQuery as CoreRyoQlQuery;
use ryo_store::tables as store_tables;
use ryo_store::tables::concepts::answer_rows::interface::AnswerRowsServicePort;
use ryo_store::tables::concepts::packed_table::types::PackedTable;
use ryo_store::tables::concepts::store::interface::{ColumnStorage, Operations};
use ryo_store::tables::concepts::{
    answer_rows, distinct, kept_indexes, packed_population, packed_table, packed_words,
    prepared_shape, store, worker_column, worker_reader, worker_room, worker_table, worker_writer,
};
use ryo_symbols::intern::interface::InternServicePort;
use ryo_symbols::intern::types::TextIds;
use ryo_symbols::intern::types::{Dictionary, DictionaryRestoreFault, DictionarySnapshot};
use ryo_symbols::lookup::interface::LookupServicePort;
use ryo_symbols::lookup::types::{
    DictionaryView, FrozenDictionary, TextBytes, TextCount, TextId, TextLookup,
};
use ryo_table::column_pool::interface::ColumnPoolServicePort as _;
use ryo_table::row_lookup::types::IndexSpare;
use ryo_table::table::interface::TableServicePort;
use ryo_table::table::types::{CellKind, ColumnName, Count, NameText};
use ryo_table::tables::interface::TablesServicePort;
use ryo_table::tables::types::WorkerShare;
use ryo_table::worker_tables::interface::WorkerTablesServicePort;
use ryo_tree::tree_lookup::interface::TreeLookupServicePort;
use ryo_tree::tree_read::types::KindBits;
use ryo_tree::trees::interface::TreesServicePort;
use ryo_validate::inbound::use_cases::validate::errors::ValidateError as CoreValidateError;
use ryo_validate::inbound::use_cases::validate::interface::ValidateUseCase;
use ryo_validate::inbound::use_cases::validate::types::ValidateRequest as CoreValidateRequest;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::{Arc, Mutex, PoisonError};

/// Build a reusable validation entry. Each request passes the SDK schema before
/// the supplied recorder measures dispatch to the selected workflow.
///
/// Implement [`ValidateUseCase`] from `idiomatic-sh-ryo-validate` and [`Instruments`]
/// from `idiomatic-instrumentation` using versions compatible with the SDK.
/// Import [`crate::query::ValidateEntryServicePort`] to call `validate`.
#[must_use = "call validate on the returned entry"]
pub fn new(
    workflow: impl ValidateUseCase,
    instruments: impl Instruments,
) -> impl ValidateEntryServicePort {
    validate_composition::build(workflow, instruments)
}

impl Validator<()> {
    /// Builds and wires a validator once over `languages` with silent instrumentation.
    ///
    /// Functions borrowing this handle can accept `&Validator<impl ValidateEntryServicePort>`
    /// with both names imported from `ryo::query`.
    #[must_use = "invoke validate() on the constructed Validator"]
    pub fn new<W, P>(
        languages: RegisteredLanguages<
            Off,
            impl TreesServicePort,
            impl InternServicePort<Instruments = Off>,
            impl SymbolTableServicePort + Clone + Send + Sync + 'static,
            LanguageConnection<W, P>,
        >,
    ) -> Validator<impl ValidateEntryServicePort>
    where
        W: WalkEngineServicePort + 'static,
        P: LinkedServicePort + 'static,
    {
        Self::instrumented(languages)
    }

    /// Builds and wires a validator once over `languages` while recording instrumentation points
    /// on the registration bundle's kit.
    #[must_use = "invoke validate() on the constructed Validator"]
    pub fn instrumented<I, W, P>(
        languages: RegisteredLanguages<
            I,
            impl TreesServicePort,
            impl InternServicePort<Instruments = I>,
            impl SymbolTableServicePort + Clone + Send + Sync + 'static,
            LanguageConnection<W, P>,
        >,
    ) -> Validator<impl ValidateEntryServicePort>
    where
        I: Instruments,
        W: WalkEngineServicePort + 'static,
        P: LinkedServicePort + 'static,
    {
        let kit = languages.provider.kit;
        let check = checker(syntax(kit.clone()), kit.clone());
        let lower = lowering(kit.clone());
        let linked = Languages(languages.connections);
        let language = build_language_port(linked, kit.clone());
        let workflow = ryo_validate::factory::new(check, lower, language, kit.clone());
        Validator {
            inner: new(workflow, kit),
        }
    }

    /// Returns the canonical RyoQL keyword spelling for `name`.
    #[must_use = "inspect the canonical operator word"]
    pub fn operator_word(name: OperatorName) -> OperatorWord<'static> {
        operator_catalog(Off).word(name)
    }
}

impl LanguageRegistrations<()> {
    /// Start an empty language registration bundle with silent instrumentation.
    #[must_use = "register providers and pass this bundle to an SDK entry"]
    pub fn new() -> RegisteredLanguages<
        Off,
        impl TreesServicePort,
        impl InternServicePort<Instruments = Off>,
        impl SymbolTableServicePort + Clone + Send + Sync + 'static,
        LanguageConnection<impl WalkEngineServicePort + 'static, impl LinkedServicePort + 'static>,
    > {
        Self::instrumented(Off)
    }

    /// Select the recorder for provider registration, validation, and all query workers.
    ///
    /// Hoists shared dictionary, row-key, row-lookup (`IndexSpare`), syntax tree, and symbol-table
    /// services once so every registered language and query worker reuses the same spare pools.
    #[must_use = "register providers and pass this bundle to an SDK entry"]
    pub fn instrumented<K>(
        kit: K,
    ) -> LanguageRegistrations<
        ProviderWiring<
            K,
            WorkerFactories<
                impl TreesServicePort,
                WorkerNames<
                    impl InternServicePort<Instruments = K>,
                    impl SymbolTableServicePort + Clone + Send + Sync + 'static,
                >,
            >,
        >,
        LanguageConnection<impl WalkEngineServicePort + 'static, impl LinkedServicePort + 'static>,
    >
    where
        K: Instruments,
    {
        let dictionaries = build_dictionaries(kit.clone());
        let trees = build_trees(kit.clone());
        let symbols = build_symbol_table(kit.clone());
        LanguageRegistrations {
            provider: ProviderWiring {
                workers: WorkerFactories {
                    names: WorkerNames {
                        dictionaries,
                        symbols,
                    },
                    trees,
                },
                kit,
            },
            connections: empty_connections(),
        }
    }
}

/// Outcome of appending one statically typed language registration to [`LanguageRegistrations`].
type Registered<K, Words, Trees, Syms, W, P> = Result<
    (
        RegisteredLanguages<K, Trees, Words, Syms, LanguageConnection<W, P>>,
        LanguageNumber,
    ),
    RegistrationError,
>;

/// Outcome of appending zero or more statically typed language connections to
/// [`LanguageRegistrations`].
type RegisteredMany<K, Words, Trees, Syms, W, P> = Result<
    (
        RegisteredLanguages<K, Trees, Words, Syms, LanguageConnection<W, P>>,
        Vec<LanguageNumber>,
    ),
    RegistrationError,
>;

impl<K, Words, Trees, Syms> ProviderWiring<K, WorkerFactories<Trees, WorkerNames<Words, Syms>>>
where
    K: Instruments,
    Words: InternServicePort<Instruments = K>,
    Trees: TreesServicePort,
    Syms: SymbolTableServicePort + Clone + Send + Sync + 'static,
{
    /// Returns the registration bundle's shared instrumentation kit.
    #[must_use = "clone or borrow the registration kit for provider wiring"]
    pub const fn kit(&self) -> &K {
        &self.kit
    }

    /// Returns the registration bundle's hoisted dictionary interning service.
    #[must_use = "pass or clone the shared dictionary service for provider wiring"]
    pub const fn dictionaries(&self) -> &Words {
        &self.workers.names.dictionaries
    }

    /// Returns the registration bundle's hoisted syntax tree service.
    #[must_use = "read the shared tree lookup or pass trees into provider wiring"]
    pub const fn trees(&self) -> &Trees {
        &self.workers.trees
    }

    /// Returns the registration bundle's hoisted symbol table service.
    #[must_use = "use or clone the shared symbol table service for provider wiring"]
    pub const fn symbols(&self) -> &Syms {
        &self.workers.names.symbols
    }

    /// Builds a relation cells encoder bound to this bundle's instrumentation kit.
    #[must_use = "pass the cells encoder into the language provider factory"]
    pub fn cells(
        &self,
    ) -> impl CellsServicePort + Clone + Send + Sync + 'static + use<K, Words, Trees, Syms> {
        ryo_relations::cells::factory::new(self.kit.clone())
    }

    /// Builds a relation catalog service bound to this bundle's instrumentation kit.
    #[must_use = "pass the relation catalog into the language provider factory"]
    pub fn catalog(
        &self,
    ) -> impl CatalogServicePort + Send + Sync + 'static + use<K, Words, Trees, Syms> {
        build_catalog(self.kit.clone())
    }

    /// Builds a relation description service bound to this bundle's instrumentation kit.
    #[must_use = "pass the relation description service into the language provider factory"]
    pub fn description(
        &self,
    ) -> impl DescriptionServicePort + Clone + Send + Sync + 'static + use<K, Words, Trees, Syms>
    {
        build_description(self.kit.clone())
    }

    /// Builds a relation vocabulary terms service bound to this bundle's instrumentation kit.
    #[must_use = "pass or clone the relation terms service for language provider roles"]
    pub fn terms(
        &self,
    ) -> impl TermsServicePort + Clone + Send + Sync + 'static + use<K, Words, Trees, Syms> {
        build_terms(self.kit.clone())
    }

    /// Builds a [`RegistrarServicePort`] sharing this bundle's hoisted symbol table and syntax
    /// tree lookup pools.
    #[must_use = "borrow the registrar when calling language provider factories"]
    pub fn registrar(
        &self,
    ) -> impl RegistrarServicePort<Trees = Trees> + 'static + use<K, Words, Trees, Syms> {
        let tokens = ryo_language::author::concepts::token_words::factory::new(
            self.workers.names.symbols.clone(),
            self.kit.clone(),
        );
        ryo_language::walk::concepts::registrar::factory::new(
            tokens,
            self.workers.trees.clone(),
            self.kit.clone(),
        )
    }

    /// Binds a provider's project and worker selection closures to this bundle's kit.
    #[must_use = "pass the project service into a language provider factory"]
    pub fn project_service<Pr, Wk>(
        &self,
        project: Pr,
        worker: Wk,
    ) -> impl ProjectServicePort<K, Pr, Wk, Project = Pr, Worker = Wk> + use<K, Words, Trees, Syms, Pr, Wk>
    {
        ryo_language::factory::new(self.kit.clone(), project, worker)
    }

    /// Builds default project-level file and context dependencies bound to this bundle's kit.
    #[must_use = "return these dependencies from the provider project closure"]
    pub fn project_dependencies(
        &self,
    ) -> ProjectDependencies<
        impl FilesServicePort + Send + Sync + 'static + use<K, Words, Trees, Syms>,
        impl ProjectContextServicePort + Send + Sync + 'static + use<K, Words, Trees, Syms>,
    > {
        ProjectDependencies {
            files: files::factory::new(self.kit.clone()),
            context: project_context::factory::new(self.kit.clone()),
        }
    }

    /// Builds per-worker roles for language providers using [`TargetRoles`].
    #[must_use = "return these roles from the provider worker closure"]
    pub fn target_roles(
        &self,
    ) -> TextRoles<
        Words,
        Trees::Lookup,
        impl CellsServicePort + Clone + Send + Sync + 'static + use<K, Words, Trees, Syms>,
        impl SourceTreesServicePort + Send + Sync + 'static + use<K, Words, Trees, Syms>,
        impl DiagnosticsServicePort + Clone + Send + Sync + 'static + use<K, Words, Trees, Syms>,
        TargetRoles<
            impl TargetsServicePort + Clone + Send + Sync + 'static + use<K, Words, Trees, Syms>,
            impl Fn(UnknownReason) -> Symbol
            + Clone
            + Send
            + Sync
            + 'static
            + use<K, Words, Trees, Syms>,
        >,
    > {
        let terms = build_terms(self.kit.clone());
        TextRoles {
            dictionaries: self.workers.names.dictionaries.clone(),
            lookup: self.workers.trees.lookup().clone(),
            cells: ryo_relations::cells::factory::new(self.kit.clone()),
            source: build_source_trees(self.kit.clone()),
            diagnostics: build_diagnostics(
                self.kit.clone(),
                self.workers.names.dictionaries.clone(),
            ),
            relations: TargetRoles {
                targets: targets::factory::new(self.kit.clone()),
                unknown_symbol: move |reason| terms.unknown_symbol(reason),
            },
        }
    }

    /// Builds per-worker roles for language providers using [`TermsServicePort`] as relations.
    #[must_use = "return these roles from the provider worker closure"]
    pub fn terms_roles(
        &self,
    ) -> TextRoles<
        Words,
        Trees::Lookup,
        impl CellsServicePort + Clone + Send + Sync + 'static + use<K, Words, Trees, Syms>,
        impl SourceTreesServicePort + Send + Sync + 'static + use<K, Words, Trees, Syms>,
        impl DiagnosticsServicePort + Clone + Send + Sync + 'static + use<K, Words, Trees, Syms>,
        impl TermsServicePort + Clone + Send + Sync + 'static + use<K, Words, Trees, Syms>,
    > {
        TextRoles {
            dictionaries: self.workers.names.dictionaries.clone(),
            lookup: self.workers.trees.lookup().clone(),
            cells: ryo_relations::cells::factory::new(self.kit.clone()),
            source: build_source_trees(self.kit.clone()),
            diagnostics: build_diagnostics(
                self.kit.clone(),
                self.workers.names.dictionaries.clone(),
            ),
            relations: build_terms(self.kit.clone()),
        }
    }

    /// Builds per-worker roles for language providers using [`BaseRoles`].
    #[must_use = "return these roles from the provider worker closure"]
    pub fn base_roles(
        &self,
    ) -> TextRoles<
        Words,
        Trees::Lookup,
        impl CellsServicePort + Clone + Send + Sync + 'static + use<K, Words, Trees, Syms>,
        impl SourceTreesServicePort + Send + Sync + 'static + use<K, Words, Trees, Syms>,
        impl DiagnosticsServicePort + Clone + Send + Sync + 'static + use<K, Words, Trees, Syms>,
        BaseRoles<
            impl TargetsServicePort + Clone + Send + Sync + 'static + use<K, Words, Trees, Syms>,
            impl TargetsServicePort + Clone + Send + Sync + 'static + use<K, Words, Trees, Syms>,
        >,
    > {
        TextRoles {
            dictionaries: self.workers.names.dictionaries.clone(),
            lookup: self.workers.trees.lookup().clone(),
            cells: ryo_relations::cells::factory::new(self.kit.clone()),
            source: build_source_trees(self.kit.clone()),
            diagnostics: build_diagnostics(
                self.kit.clone(),
                self.workers.names.dictionaries.clone(),
            ),
            relations: BaseRoles {
                links: targets::factory::new(self.kit.clone()),
                base: targets::factory::new(self.kit.clone()),
            },
        }
    }

    /// Builds per-worker roles for language providers using [`DecodedServicePort`] as relations.
    #[must_use = "return these roles from the provider worker closure"]
    pub fn decoded_roles(
        &self,
    ) -> TextRoles<
        Words,
        Trees::Lookup,
        impl CellsServicePort + Clone + Send + Sync + 'static + use<K, Words, Trees, Syms>,
        impl SourceTreesServicePort + Send + Sync + 'static + use<K, Words, Trees, Syms>,
        impl DiagnosticsServicePort + Clone + Send + Sync + 'static + use<K, Words, Trees, Syms>,
        impl DecodedServicePort + Clone + Send + Sync + 'static + use<K, Words, Trees, Syms>,
    > {
        TextRoles {
            dictionaries: self.workers.names.dictionaries.clone(),
            lookup: self.workers.trees.lookup().clone(),
            cells: ryo_relations::cells::factory::new(self.kit.clone()),
            source: build_source_trees(self.kit.clone()),
            diagnostics: build_diagnostics(
                self.kit.clone(),
                self.workers.names.dictionaries.clone(),
            ),
            relations: decoded::factory::new(self.kit.clone()),
        }
    }

    /// Builds per-worker roles for language providers using [`TargetsServicePort`] as relations.
    #[must_use = "return these roles from the provider worker closure"]
    pub fn targets_roles(
        &self,
    ) -> TextRoles<
        Words,
        Trees::Lookup,
        impl CellsServicePort + Clone + Send + Sync + 'static + use<K, Words, Trees, Syms>,
        impl SourceTreesServicePort + Send + Sync + 'static + use<K, Words, Trees, Syms>,
        impl DiagnosticsServicePort + Clone + Send + Sync + 'static + use<K, Words, Trees, Syms>,
        impl TargetsServicePort + Clone + Send + Sync + 'static + use<K, Words, Trees, Syms>,
    > {
        TextRoles {
            dictionaries: self.workers.names.dictionaries.clone(),
            lookup: self.workers.trees.lookup().clone(),
            cells: ryo_relations::cells::factory::new(self.kit.clone()),
            source: build_source_trees(self.kit.clone()),
            diagnostics: build_diagnostics(
                self.kit.clone(),
                self.workers.names.dictionaries.clone(),
            ),
            relations: targets::factory::new(self.kit.clone()),
        }
    }

    /// Builds per-worker roles for language providers using [`ReaderRoles`] with plain `settings`.
    #[must_use = "return these roles from the provider worker closure"]
    pub fn reader_roles<S>(
        &self,
        settings: S,
    ) -> TextRoles<
        Words,
        Trees::Lookup,
        impl CellsServicePort + Clone + Send + Sync + 'static + use<K, Words, Trees, Syms, S>,
        ReaderRoles<
            impl TermsServicePort + Clone + Send + Sync + 'static + use<K, Words, Trees, Syms, S>,
            impl WalkServicePort + Send + Sync + 'static + use<K, Words, Trees, Syms, S>,
        >,
        impl DiagnosticsServicePort + Clone + Send + Sync + 'static + use<K, Words, Trees, Syms, S>,
        S,
    >
    where
        S: Clone + Send + Sync + 'static,
    {
        TextRoles {
            dictionaries: self.workers.names.dictionaries.clone(),
            lookup: self.workers.trees.lookup().clone(),
            cells: ryo_relations::cells::factory::new(self.kit.clone()),
            source: ReaderRoles {
                terms: build_terms(self.kit.clone()),
                selector: ryo_language::walk::factory::new(self.kit.clone()),
            },
            diagnostics: build_diagnostics(
                self.kit.clone(),
                self.workers.names.dictionaries.clone(),
            ),
            relations: settings,
        }
    }

    /// Builds per-worker roles for language providers using [`ExpansionRoles`].
    #[must_use = "return these roles from the provider worker closure"]
    pub fn expansion_roles(
        &self,
    ) -> TextRoles<
        Words,
        Trees::Lookup,
        impl CellsServicePort + Clone + Send + Sync + 'static + use<K, Words, Trees, Syms>,
        (),
        (),
        ExpansionRoles<
            impl ElementReadsServicePort + Clone + Send + Sync + 'static + use<K, Words, Trees, Syms>,
            impl DecodedServicePort + Clone + Send + Sync + 'static + use<K, Words, Trees, Syms>,
            impl SymbolTableServicePort + Clone + Send + Sync + 'static + use<K, Words, Trees, Syms>,
            impl NamesServicePort + Clone + Send + Sync + 'static + use<K, Words, Trees, Syms>,
            impl BuildersServicePort + Send + Sync + 'static + use<K, Words, Trees, Syms>,
            impl ExpansionMarksServicePort + Send + Sync + 'static + use<K, Words, Trees, Syms>,
            impl ShapesServicePort + Clone + Send + Sync + 'static + use<K, Words, Trees, Syms>,
            impl KeysServicePort + Clone + Send + Sync + 'static + use<K, Words, Trees, Syms>,
        >,
    > {
        let reads = element_reads::factory::new(self.kit.clone());
        let syms = symbol_table::factory::new(build_terms(self.kit.clone()), self.kit.clone());
        let shared_keys = keys::factory::new(self.kit.clone());
        TextRoles {
            dictionaries: self.workers.names.dictionaries.clone(),
            lookup: self.workers.trees.lookup().clone(),
            cells: ryo_relations::cells::factory::new(self.kit.clone()),
            source: (),
            diagnostics: (),
            relations: ExpansionRoles {
                elements: reads.clone(),
                decoded: decoded::factory::new(self.kit.clone()),
                symbols: syms.clone(),
                names: names::factory::new(syms.clone(), self.kit.clone()),
                builders: builders::factory::new(self.kit.clone(), reads.clone(), syms),
                expansion_marks: expansion_marks::factory::new(self.kit.clone(), reads),
                shapes: shapes::factory::new(self.kit.clone(), shared_keys.clone()),
                index: shared_keys,
            },
        }
    }

    /// Builds per-worker roles for language providers using unit `()` relations.
    #[must_use = "return these roles from the provider worker closure"]
    pub fn text_roles(
        &self,
    ) -> TextRoles<
        Words,
        Trees::Lookup,
        impl CellsServicePort + Clone + Send + Sync + 'static + use<K, Words, Trees, Syms>,
        impl SourceTreesServicePort + Send + Sync + 'static + use<K, Words, Trees, Syms>,
        impl DiagnosticsServicePort + Clone + Send + Sync + 'static + use<K, Words, Trees, Syms>,
        (),
    > {
        TextRoles {
            dictionaries: self.workers.names.dictionaries.clone(),
            lookup: self.workers.trees.lookup().clone(),
            cells: ryo_relations::cells::factory::new(self.kit.clone()),
            source: build_source_trees(self.kit.clone()),
            diagnostics: build_diagnostics(
                self.kit.clone(),
                self.workers.names.dictionaries.clone(),
            ),
            relations: (),
        }
    }

    /// Builds per-worker roles for language providers using [`FlowRoles`].
    #[must_use = "return these roles from the provider worker closure"]
    pub fn flow_roles(
        &self,
    ) -> TextRoles<
        Words,
        Trees::Lookup,
        impl CellsServicePort + Clone + Send + Sync + 'static + use<K, Words, Trees, Syms>,
        impl SourceTreesServicePort + Send + Sync + 'static + use<K, Words, Trees, Syms>,
        impl DiagnosticsServicePort + Clone + Send + Sync + 'static + use<K, Words, Trees, Syms>,
        FlowRoles<
            impl KeysServicePort + Clone + Send + Sync + 'static + use<K, Words, Trees, Syms>,
            impl SourceTreesServicePort + Send + Sync + 'static + use<K, Words, Trees, Syms>,
            impl DecodedServicePort + Clone + Send + Sync + 'static + use<K, Words, Trees, Syms>,
            impl FlowServicePort + Clone + Send + Sync + 'static + use<K, Words, Trees, Syms>,
            impl TermsServicePort + Clone + Send + Sync + 'static + use<K, Words, Trees, Syms>,
        >,
    > {
        TextRoles {
            dictionaries: self.workers.names.dictionaries.clone(),
            lookup: self.workers.trees.lookup().clone(),
            cells: ryo_relations::cells::factory::new(self.kit.clone()),
            source: build_source_trees(self.kit.clone()),
            diagnostics: build_diagnostics(
                self.kit.clone(),
                self.workers.names.dictionaries.clone(),
            ),
            relations: FlowRoles {
                terms: build_terms(self.kit.clone()),
                flow_words: flow::factory::new(self.kit.clone()),
                keys: keys::factory::new(self.kit.clone()),
                flow_source: build_source_trees(self.kit.clone()),
                decoded: decoded::factory::new(self.kit.clone()),
            },
        }
    }
}

impl<K, Words, Trees, Syms> ProviderWiring<K, WorkerFactories<Trees, WorkerNames<Words, Syms>>>
where
    Words: Clone,
    Trees: Clone,
    Syms: Clone,
{
    /// Rebinds this wiring bundle to a worker's instrumentation kit `kit`.
    #[must_use = "construct worker roles from the rebound wiring"]
    pub fn with_kit(&self, kit: K) -> Self {
        Self {
            kit,
            workers: self.workers.clone(),
        }
    }
}

/// Builds the default per-worker source-tree service bound to `kit`.
fn build_source_trees<K>(kit: K) -> impl SourceTreesServicePort + Send + Sync + 'static
where
    K: Instruments,
{
    let syms = symbol_table::factory::new(build_terms(kit.clone()), kit.clone());
    let reads = element_reads::factory::new(kit.clone());
    let builder = builders::factory::new(kit.clone(), reads, syms);
    source_trees::factory::new(kit, builder, |_, _, _| {})
}

/// Builds the per-worker diagnostics service bound to `kit` and `dictionaries`.
fn build_diagnostics<K, Words>(
    kit: K,
    dictionaries: Words,
) -> impl DiagnosticsServicePort + Clone + Send + Sync + 'static
where
    K: Instruments,
    Words: InternServicePort<Instruments = K> + 'static,
{
    diagnostics::factory::new(
        kit.clone(),
        dictionaries,
        ryo_relations::cells::factory::new(kit),
    )
}

/// Validates and appends `incoming` connections onto `registrations`, lifting existing and new
/// walk/project engines into static [`EitherWalkService`] / [`EitherProjectService`] dispatch.
fn append_connections<K, Words, Trees, Syms, W, P, W2, P2>(
    registrations: RegisteredLanguages<K, Trees, Words, Syms, LanguageConnection<W, P>>,
    incoming: Vec<LanguageConnection<W2, P2>>,
) -> RegisteredMany<K, Words, Trees, Syms, EitherWalkService<W, W2>, EitherProjectService<P, P2>>
where
    K: Instruments,
    W: WalkEngineServicePort + 'static,
    P: LinkedServicePort + 'static,
    W2: WalkEngineServicePort + 'static,
    P2: LinkedServicePort + 'static,
{
    let mut declared: Vec<DeclaredLanguage<'_>> =
        Vec::with_capacity(registrations.connections.len() + incoming.len());
    for entry in &registrations.connections {
        let reg = entry.as_ref();
        declared.push(DeclaredLanguage {
            name: &reg.identity.name,
            relations: reg.walk.named_declarations(),
        });
    }
    let mut numbers: Vec<LanguageNumber> = Vec::with_capacity(incoming.len());
    for entry in &incoming {
        let reg = entry.as_ref();
        let candidate = DeclaredLanguage {
            name: &reg.identity.name,
            relations: reg.walk.named_declarations(),
        };
        let number = query_types::check_declared_compatible(&declared, &candidate)?;
        declared.push(candidate);
        numbers.push(number);
    }
    let mut connections: Vec<
        LanguageConnection<EitherWalkService<W, W2>, EitherProjectService<P, P2>>,
    > = Vec::with_capacity(registrations.connections.len() + incoming.len());
    for prior in registrations.connections {
        let reg = prior.as_ref();
        let lifted = ryo_language::connection::factory::new(
            EitherWalkService::First(Arc::clone(&reg.walk)),
            EitherProjectService::First(Arc::clone(&reg.project)),
            registrations.provider.kit.clone(),
        )
        .connect(reg.identity.name.clone(), reg.identity.build.clone());
        connections.push(lifted);
    }
    for added in incoming {
        let reg = added.as_ref();
        let lifted = ryo_language::connection::factory::new(
            EitherWalkService::Second(Arc::clone(&reg.walk)),
            EitherProjectService::Second(Arc::clone(&reg.project)),
            registrations.provider.kit.clone(),
        )
        .connect(reg.identity.name.clone(), reg.identity.build.clone());
        connections.push(lifted);
    }
    Ok((
        LanguageRegistrations {
            provider: registrations.provider,
            connections,
        },
        numbers,
    ))
}

impl<K, Words, Trees, Syms, W, P>
    RegisteredLanguages<K, Trees, Words, Syms, LanguageConnection<W, P>>
where
    K: Instruments,
    Words: InternServicePort<Instruments = K>,
    Trees: TreesServicePort,
    Syms: SymbolTableServicePort + Clone + Send + Sync + 'static,
    W: WalkEngineServicePort + 'static,
    P: LinkedServicePort + 'static,
{
    /// Registers a per-file [`WalkProviderServicePort`] factory paired with a [`LinkedServicePort`]
    /// project engine, validating its fixed vocabulary and wiring it to this bundle's hoisted
    /// dictionaries, syntax trees, and symbol-table services.
    ///
    /// # Errors
    ///
    /// Returns [`RegistrationError`] if the walk's fixed vocabulary is invalid, if `name` is
    /// already registered, if named-relation column schemas conflict, or if capacity is exceeded.
    pub fn with_walk<F, Wk, Pr, MW, MP>(
        self,
        name: LanguageName,
        build: LanguageBuild,
        make_worker: MW,
        make_project: MP,
    ) -> Registered<
        K,
        Words,
        Trees,
        Syms,
        impl WalkEngineServicePort + 'static,
        impl LinkedServicePort + 'static,
    >
    where
        F: Fn() -> Wk + Send + Sync + 'static,
        Wk: WalkProviderServicePort<Instruments = K> + 'static,
        Pr: LinkedServicePort + 'static,
        MW: FnOnce(&K, &Words) -> F,
        MP: FnOnce(&K) -> Pr,
    {
        let worker_factory = make_worker(
            &self.provider.kit,
            &self.provider.workers.names.dictionaries,
        );
        let author = ryo_language::author::factory::new(
            self.provider.workers.names.dictionaries.clone(),
            self.provider.kit.clone(),
        );
        let checked = CheckedVocabulary::try_from((worker_factory, author, &self.provider.kit))?;
        let tokens = ryo_language::author::concepts::token_words::factory::new(
            self.provider.workers.names.symbols.clone(),
            self.provider.kit.clone(),
        );
        let cells = ryo_relations::cells::factory::new(self.provider.kit.clone());
        let writers = ryo_language::connection::concepts::filler_writer::factory::new(
            cells,
            self.provider.kit.clone(),
        );
        let facts = ryo_language::connection::concepts::facts::factory::new(
            writers,
            self.provider.kit.clone(),
        );
        let visits = ryo_language::connection::concepts::parsed_file_visit::factory::new(
            facts,
            self.provider.kit.clone(),
        );
        let walk = ryo_language::walk::concepts::numbered::factory::new(
            checked,
            ReaderParts {
                tokens,
                trees: self.provider.workers.trees.clone(),
                visits,
            },
            self.provider.kit.clone(),
            build_catalog(self.provider.kit.clone()),
            build_description(self.provider.kit.clone()),
        );
        let project = make_project(&self.provider.kit);
        let connection =
            ryo_language::connection::factory::new(walk, project, self.provider.kit.clone())
                .connect(name, build);
        let (registrations, numbers) = append_connections(self, vec![connection])?;
        let number = numbers
            .into_iter()
            .next()
            .ok_or(RegistrationError::CapacityExceeded)?;
        Ok((registrations, number))
    }

    /// Registers one or more statically typed [`LanguageConnection`]s built with this bundle's
    /// hoisted wiring services, validating duplicate language names, named-relation column schema
    /// compatibility, and capacity before lifting into static dispatch.
    ///
    /// # Errors
    ///
    /// Returns [`RegistrationError`] if any provider reports a [`FixedNamesError`], if any
    /// language name duplicates an existing or earlier-returned language, if named-relation column
    /// schemas conflict, or if registration capacity is exceeded.
    pub fn with_connections<W2, P2, B>(
        self,
        build: B,
    ) -> RegisteredMany<
        K,
        Words,
        Trees,
        Syms,
        impl WalkEngineServicePort + 'static,
        impl LinkedServicePort + 'static,
    >
    where
        W2: WalkEngineServicePort + 'static,
        P2: LinkedServicePort + 'static,
        B: FnOnce(
            ProviderWiring<K, WorkerFactories<Trees, WorkerNames<Words, Syms>>>,
        ) -> Result<Vec<LanguageConnection<W2, P2>>, FixedNamesError>,
    {
        let wiring = self.provider.clone();
        let incoming = build(wiring)?;
        append_connections(self, incoming)
    }

    /// Registers a single statically typed [`LanguageConnection`] built with this bundle's hoisted
    /// wiring services (for example, any official `ryo_<lang>::factory::new` provider).
    ///
    /// # Errors
    ///
    /// Returns [`RegistrationError`] if the provider reports a [`FixedNamesError`], if its
    /// language name is already registered, if named-relation column schemas conflict, or if
    /// registration capacity is exceeded.
    pub fn with_provider<W2, P2, B>(
        self,
        build: B,
    ) -> Registered<
        K,
        Words,
        Trees,
        Syms,
        impl WalkEngineServicePort + 'static,
        impl LinkedServicePort + 'static,
    >
    where
        W2: WalkEngineServicePort + 'static,
        P2: LinkedServicePort + 'static,
        B: FnOnce(
            ProviderWiring<K, WorkerFactories<Trees, WorkerNames<Words, Syms>>>,
        ) -> Result<LanguageConnection<W2, P2>, FixedNamesError>,
    {
        let (registrations, numbers) =
            self.with_connections(|wiring| build(wiring).map(|connection| vec![connection]))?;
        let number = numbers
            .into_iter()
            .next()
            .ok_or(RegistrationError::CapacityExceeded)?;
        Ok((registrations, number))
    }
}

impl From<Workers> for WorkerPool<Off> {
    fn from(workers: Workers) -> Self {
        let clamped = run_types::clamp_to_host(workers, run_types::host_worker_count());
        Self {
            selection: SchedulerSelection::Rayon(QueryWorkers(u32::from(clamped))),
            workers: clamped,
            kit: Off,
        }
    }
}

impl WorkerPool<()> {
    /// Builds a Rayon worker pool sized to the host's available parallelism, preserving `kit` for
    /// eager `verify()` checks.
    #[must_use = "pass the WorkerPool into Linter or Runner"]
    pub fn default_with<I>(kit: I) -> WorkerPool<I> {
        let host = run_types::host_worker_count();
        WorkerPool {
            selection: SchedulerSelection::Rayon(QueryWorkers(u32::from(host))),
            workers: host,
            kit,
        }
    }

    /// Builds a Rayon worker pool clamped to host parallelism, preserving `kit` for eager
    /// `verify()` checks.
    #[must_use = "pass the WorkerPool into Linter or Runner"]
    pub fn with_workers<I>(workers: Workers, kit: I) -> WorkerPool<I> {
        let clamped = run_types::clamp_to_host(workers, run_types::host_worker_count());
        WorkerPool {
            selection: SchedulerSelection::Rayon(QueryWorkers(u32::from(clamped))),
            workers: clamped,
            kit,
        }
    }

    /// Builds a single-worker pool that runs every job inline on the calling thread, preserving
    /// `kit` for eager `verify()` checks.
    #[must_use = "pass the WorkerPool into Linter or Runner"]
    pub fn current_thread<I>(kit: I) -> WorkerPool<I> {
        WorkerPool {
            selection: SchedulerSelection::Sequential,
            workers: WorkerCount::from(1_u32),
            kit,
        }
    }

    /// Builds an unavailable worker pool carrying `reason` for error-path verification.
    #[must_use = "pass the unavailable WorkerPool into Linter or Runner"]
    pub fn unavailable(reason: impl Into<QueryDiagnostic>) -> WorkerPool<Off> {
        WorkerPool {
            selection: SchedulerSelection::Unavailable(reason.into()),
            workers: WorkerCount::from(1_u32),
            kit: Off,
        }
    }
}

impl<K: Instruments> WorkerPool<K> {
    /// Eagerly validates that this pool configuration can initialize and dispatch work, recording
    /// scheduler instrumentation points on the pool's kit.
    ///
    /// # Errors
    ///
    /// Returns [`SchedulerError`] if the configured scheduler is unavailable or fails to start.
    pub fn verify(&self) -> Result<(), SchedulerError> {
        verify_scheduler_with(&self.selection, self.kit.clone())
    }
}

impl CacheAdapter<()> {
    /// Returns a store that keeps nothing between rounds; suitable for single-call processes.
    #[must_use = "pass the store into Linter::new or Linter::instrumented"]
    pub fn off() -> CacheAdapter<impl CacheEntryServicePort> {
        Self::off_with(Off)
    }

    /// Returns a discard store reporting its cache operations on the caller's kit.
    #[must_use = "pass the store into Linter::new or Linter::instrumented"]
    pub fn off_with<I>(kit: I) -> CacheAdapter<impl CacheEntryServicePort>
    where
        I: Instruments,
    {
        Self::for_run(LinterCache::Off, kit)
    }

    /// Bind a caller-selected retention policy without changing the linter type.
    #[must_use = "pass the store into the linter"]
    pub fn for_run(
        cache: LinterCache,
        kit: impl Instruments,
    ) -> CacheAdapter<impl CacheEntryServicePort> {
        let spec = match cache {
            LinterCache::Off => CacheStoreSpec::Discard,
            LinterCache::Memory => CacheStoreSpec::Memory,
            LinterCache::At(directory) => CacheStoreSpec::File {
                connections: cache_connections::connect(),
                location: CacheLocation::from(CacheSettingsSchema {
                    directory: directory.0,
                    build: CacheBuild::Running,
                }),
            },
        };
        open_store(spec, kit)
    }

    /// Returns an in-process store that reuses findings across repeated rounds on one `Linter`.
    #[must_use = "pass the store into Linter::new or Linter::instrumented"]
    pub fn memory() -> CacheAdapter<impl CacheEntryServicePort> {
        Self::memory_with(Off)
    }

    /// Returns an in-process findings store instrumented with `kit`.
    #[must_use = "pass the store into Linter::new or Linter::instrumented"]
    pub fn memory_with<I>(kit: I) -> CacheAdapter<impl CacheEntryServicePort>
    where
        I: Instruments,
    {
        Self::for_run(LinterCache::Memory, kit)
    }

    /// Returns a persistent store at `directory` scoped to the running binary's build identity.
    #[must_use = "pass the store into Linter::new or Linter::instrumented"]
    pub fn at(directory: PathBuf) -> CacheAdapter<impl CacheEntryServicePort> {
        Self::at_with(directory, Off)
    }

    /// Returns a persistent store at `directory` instrumented with `kit`.
    #[must_use = "pass the store into Linter::new or Linter::instrumented"]
    pub fn at_with<I>(directory: PathBuf, kit: I) -> CacheAdapter<impl CacheEntryServicePort>
    where
        I: Instruments,
    {
        Self::for_run(LinterCache::At(directory.into()), kit)
    }

    /// Resolve the build and directory once for both findings and pack storage.
    #[cfg(test)]
    pub(crate) fn at_with_build(
        directory: PathBuf,
        build: CacheBuild,
        kit: impl Instruments,
    ) -> CacheAdapter<impl CacheEntryServicePort> {
        let connections = cache_connections::connect();
        let location = CacheLocation::from(CacheSettingsSchema { directory, build });
        let spec = CacheStoreSpec::File {
            connections,
            location,
        };
        open_store(spec, kit)
    }
}

impl ReportAdapter<()> {
    /// Wraps a caller-supplied [`ReportEntryServicePort`] implementation as a [`ReportAdapter`].
    #[must_use = "pass the custom report adapter into Linter::instrumented"]
    pub const fn custom<R>(entry: R) -> ReportAdapter<R>
    where
        R: ReportEntryServicePort,
    {
        ReportAdapter { entry, writer: () }
    }

    /// Returns a report sink that discards every round tally.
    #[must_use = "pass the session report sink into Linter::instrumented"]
    pub fn off() -> ReportAdapter<impl ReportEntryServicePort> {
        ReportAdapter {
            writer: (),
            entry: report_composition::build(ReportSinkSpec::Off, RoundPolicy::All, Off),
        }
    }

    /// Returns a cloneable `CHECK_SESSION live` sink using silent instrumentation.
    #[must_use = "clone the sink, pass one clone to Linter::instrumented, and write after the run"]
    pub fn check_session_line()
    -> ReportAdapter<impl ReportEntryServicePort, SessionLineWriter<impl ReportEntryServicePort>>
    {
        Self::check_session_line_with(Off)
    }

    /// Returns a cloneable `CHECK_SESSION live` sink instrumented with `kit`.
    #[must_use = "clone the sink, pass one clone to Linter::instrumented, and write after the run"]
    pub fn check_session_line_with<I>(
        kit: I,
    ) -> ReportAdapter<impl ReportEntryServicePort, SessionLineWriter<impl ReportEntryServicePort>>
    where
        I: Instruments,
    {
        let conn = report_connections::connect();
        let entry = report_composition::build(
            ReportSinkSpec::SessionLine {
                capacity: conn.capacity,
            },
            RoundPolicy::NonEmpty,
            kit,
        );
        let writer = SessionLineWriter {
            entry: entry.clone(),
        };
        ReportAdapter { entry, writer }
    }

    /// Returns a sink emitting `ryo::node_counters` events using silent instrumentation.
    #[must_use = "pass the session report sink into Linter::instrumented"]
    pub fn node_counters_event() -> ReportAdapter<impl ReportEntryServicePort> {
        Self::node_counters_event_with(Off)
    }

    /// Returns a sink emitting `ryo::node_counters` events instrumented with `kit`.
    #[must_use = "pass the session report sink into Linter::instrumented"]
    pub fn node_counters_event_with(
        kit: impl Instruments,
    ) -> ReportAdapter<impl ReportEntryServicePort> {
        ReportAdapter {
            writer: (),
            entry: report_composition::build(ReportSinkSpec::NodeCounters, RoundPolicy::All, kit),
        }
    }
}

impl Linter<()> {
    /// Builds and wires every part of the linter once with silent instrumentation (`instrumentation::Off`)
    /// and a silent session report sink.
    ///
    /// Functions borrowing this handle can accept `&Linter<impl LintEntryServicePort>`
    /// with both names imported from `ryo::query`.
    #[must_use = "invoke lint() on the constructed Linter"]
    pub fn new<C, PK, W, P>(
        languages: RegisteredLanguages<
            Off,
            impl TreesServicePort,
            impl InternServicePort<Instruments = Off>,
            impl SymbolTableServicePort + Clone + Send + Sync + 'static,
            LanguageConnection<W, P>,
        >,
        pool: WorkerPool<PK>,
        cache: CacheAdapter<C>,
    ) -> Linter<impl LintEntryServicePort>
    where
        C: CacheEntryServicePort + 'static,
        W: WalkEngineServicePort + 'static,
        P: LinkedServicePort + 'static,
    {
        linter_with_memory(
            languages,
            pool,
            MemorySelection::SysinfoUnbounded,
            cache.entry,
            ReportAdapter::off().entry,
        )
    }

    /// Builds and wires every part of the linter once with silent instrumentation, an explicit
    /// resident-memory [`MemoryBudget`], and a silent session report sink.
    #[must_use = "invoke lint() on the constructed Linter"]
    pub fn with_memory<C, PK, W, P>(
        languages: RegisteredLanguages<
            Off,
            impl TreesServicePort,
            impl InternServicePort<Instruments = Off>,
            impl SymbolTableServicePort + Clone + Send + Sync + 'static,
            LanguageConnection<W, P>,
        >,
        pool: WorkerPool<PK>,
        memory: MemoryBudget,
        cache: CacheAdapter<C>,
    ) -> Linter<impl LintEntryServicePort>
    where
        C: CacheEntryServicePort + 'static,
        W: WalkEngineServicePort + 'static,
        P: LinkedServicePort + 'static,
    {
        linter_with_memory(
            languages,
            pool,
            MemorySelection::from(memory),
            cache.entry,
            ReportAdapter::off().entry,
        )
    }

    /// Builds and wires every part of the linter once with the registration bundle's instruments and
    /// session `report` sink.
    #[must_use = "invoke lint() on the constructed Linter"]
    pub fn instrumented<C, K, PK, R, RW, W, P>(
        languages: RegisteredLanguages<
            K,
            impl TreesServicePort,
            impl InternServicePort<Instruments = K>,
            impl SymbolTableServicePort + Clone + Send + Sync + 'static,
            LanguageConnection<W, P>,
        >,
        pool: WorkerPool<PK>,
        cache: CacheAdapter<C>,
        report: ReportAdapter<R, RW>,
    ) -> Linter<impl LintEntryServicePort>
    where
        K: Instruments,
        C: CacheEntryServicePort + 'static,
        R: ReportEntryServicePort + 'static,
        W: WalkEngineServicePort + 'static,
        P: LinkedServicePort + 'static,
    {
        linter_with_memory(
            languages,
            pool,
            MemorySelection::SysinfoUnbounded,
            cache.entry,
            report.entry,
        )
    }
}

impl Runner<()> {
    /// Builds and wires a tabular query runner once over `languages`, `pool`, and `memory` with
    /// silent instrumentation (`instrumentation::Off`).
    ///
    /// Functions borrowing this handle can accept `&Runner<impl RunEntryServicePort>`
    /// with both names imported from `ryo::query`.
    #[must_use = "invoke run() on the constructed Runner"]
    pub fn new<PK, W, P>(
        languages: RegisteredLanguages<
            Off,
            impl TreesServicePort,
            impl InternServicePort<Instruments = Off>,
            impl SymbolTableServicePort + Clone + Send + Sync + 'static,
            LanguageConnection<W, P>,
        >,
        pool: WorkerPool<PK>,
        memory: MemoryBudget,
    ) -> Runner<impl RunEntryServicePort>
    where
        W: WalkEngineServicePort + 'static,
        P: LinkedServicePort + 'static,
    {
        Self::instrumented(languages, pool, memory)
    }

    /// Builds and wires a tabular query runner once over `languages`, `pool`, and `memory` while
    /// recording instrumentation points on the registration bundle's kit.
    #[must_use = "invoke run() on the constructed Runner"]
    pub fn instrumented<K, PK, W, P>(
        languages: RegisteredLanguages<
            K,
            impl TreesServicePort,
            impl InternServicePort<Instruments = K>,
            impl SymbolTableServicePort + Clone + Send + Sync + 'static,
            LanguageConnection<W, P>,
        >,
        pool: WorkerPool<PK>,
        memory: MemoryBudget,
    ) -> Runner<impl RunEntryServicePort>
    where
        K: Instruments,
        W: WalkEngineServicePort + 'static,
        P: LinkedServicePort + 'static,
    {
        runner_with_memory(languages, pool, MemorySelection::from(memory))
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
/// while preserving instrumentation on all measured dictionary paths.
#[derive(Clone, Debug)]
struct SdkInternService<I>(I);

impl<I: Instruments> LookupServicePort for SdkInternService<I> {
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

impl<I: Instruments> InternServicePort for SdkInternService<I> {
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

    fn snapshot_frozen(&self, words: &FrozenDictionary) -> DictionarySnapshot {
        raw_dictionaries(Off).snapshot_frozen(words)
    }

    fn restore_frozen(
        &self,
        snapshot: DictionarySnapshot,
    ) -> Result<FrozenDictionary, DictionaryRestoreFault> {
        raw_dictionaries(Off).restore_frozen(snapshot)
    }
}

/// Assembles a compact dictionary interning service bound to `kit`.
fn build_dictionaries<I>(kit: I) -> SdkInternService<I>
where
    I: Instruments,
{
    SdkInternService(kit)
}

/// Constructs the underlying `TermsService` bound to `kit`.
fn raw_terms<I>(kit: I) -> impl TermsServicePort + Send + Sync + Clone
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
/// while avoiding per-call allocations and preserving instrumentation on `words_of`.
#[derive(Clone, Debug)]
struct SdkTermsService<I> {
    /// Instrumentation kit bound for measured vocabulary queries (`words_of`).
    kit: I,
    /// Pre-collected declared vocabulary terms built once at composition.
    declared: Arc<[DeclaredTerm]>,
}

impl<I: Instruments> TermsServicePort for SdkTermsService<I> {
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

/// Assembles the compact relation vocabulary terms service bound to `kit`.
fn build_terms<I>(kit: I) -> SdkTermsService<I>
where
    I: Instruments,
{
    let declared: Arc<[DeclaredTerm]> = raw_terms(Off).declared_terms().collect();
    SdkTermsService { kit, declared }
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

/// Assembles the syntax tree service with a hoisted `IndexSpare` lookup pool.
fn build_trees<I>(kit: I) -> impl TreesServicePort
where
    I: Instruments,
{
    let row_lookup = ryo_table::row_lookup::factory::new(kit.clone(), IndexSpare::default());
    let lookup = ryo_tree::tree_lookup::factory::new(
        kit.clone(),
        row_lookup,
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

/// Assembles the row table service with hoisted `KeysService` (`row_key`) and `IndexSpare`
/// (`row_lookup`) spare pools.
fn build_table<I>(kit: I) -> impl TableServicePort
where
    I: Instruments,
{
    let keys = ryo_table::row_key::factory::new(kit.clone());
    let lookup = ryo_table::row_lookup::factory::new(kit.clone(), IndexSpare::default());
    ryo_table::factory::new(kit, keys, lookup)
}

/// Builds the answer-row writer/reader factory for one worker store.
fn make_answer_rows<I>(kit: I) -> impl AnswerRowsServicePort
where
    I: Instruments,
{
    let answer_kit = kit.clone();
    answer_rows::factory::new(
        move |shape, capacity| {
            let read_kit = answer_kit.clone();
            store_tables::concepts::answer_writer::factory::new(
                shape,
                capacity,
                move |decl, rows| {
                    store_tables::concepts::answer_reader::factory::new(decl, rows, &read_kit)
                },
                &answer_kit,
            )
        },
        kit,
    )
}

/// Assembles worker-local table stores sharing hoisted `column_pool`, `row_key`, `row_lookup`,
/// and `table` spare pools outside the per-worker closure.
fn build_stores<I, Tbl>(kit: I, table: Tbl) -> impl TablesServicePort + Clone + Send + 'static
where
    I: Instruments,
    Tbl: TableServicePort + 'static,
{
    let pool = ryo_column_pool::factory::new(kit.clone());
    let keys = table.clone().row_key();
    let lookup = table.clone().row_lookup();
    let instruments = kit.clone();
    let inspect_kit = kit.clone();
    let inspect = move |block: &PackedTable| {
        store_tables::concepts::packed_reader::factory::new(block, &inspect_kit)
    };
    let worker_reader = inspect.clone();
    ryo_store::factory::new(
        move |share: WorkerShare| {
            let guard = pool.share(share);
            let rooms = Rc::new(worker_room::factory::new(kit.clone()));
            let storage = ColumnStorage {
                encoder: packed_words::factory::new(kit.clone()),
                receiver: packed_table::factory::new(
                    Rc::clone(&rooms),
                    worker_reader.clone(),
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
            let answers = make_answer_rows(kit.clone());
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

/// Assembles the linked languages port over `languages`.
fn build_language_port<W, P, I>(
    languages: Languages<W, P>,
    kit: I,
) -> impl LanguagePortServicePort<Walk = W, Project = P, Instruments = I>
where
    W: WalkEngineServicePort + 'static,
    P: LinkedServicePort + 'static,
    I: Instruments,
{
    let registry = ryo_language::connection::concepts::languages::factory::new(
        languages,
        ryo_language::connection::concepts::vocabulary::factory::new(kit.clone()),
        kit.clone(),
    );
    let delivery = ryo_language::connection::concepts::project_rows::factory::new(kit.clone());
    ryo_language::connection::concepts::language_port::factory::new(registry, delivery, kit)
}

/// Collects static skipped directory names across all registered languages.
fn language_skips_of<W, P, I>(languages: &Languages<W, P>, kit: I) -> Arc<[FilePath]>
where
    W: WalkEngineServicePort + 'static,
    P: LinkedServicePort + 'static,
    I: Instruments,
{
    let registry = ryo_language::connection::concepts::languages::factory::new(
        Languages(languages.0.clone()),
        ryo_language::connection::concepts::vocabulary::factory::new(kit.clone()),
        kit,
    );
    registry
        .skipped()
        .0
        .into_keys()
        .map(|directory| FilePath::from(String::from(<&str>::from(directory))))
        .collect()
}

/// Assembles the RyoQL program text grammar service bound to `kit`.
fn build_grammar<I>(kit: I) -> impl ProgramTextServicePort
where
    I: Instruments,
{
    ryo_ryoql::program_text::factory::new(
        ryo_ryoql::program_line::factory::new(
            ryo_ryoql::query_syntax::factory::new(
                ryo_ryoql::query_tokens::factory::new(kit.clone()),
                kit.clone(),
            ),
            ryo_ryoql::query_tokens::factory::new(kit.clone()),
            kit.clone(),
        ),
        ryo_ryoql::program::factory::new(kit.clone()),
        kit,
    )
}

/// Bind the SDK's RyoQL document reader to its recorder.
pub(crate) fn syntax<I>(kit: I) -> impl RyoQlSyntaxServicePort
where
    I: Instruments,
{
    ryo_ryoql::ryo_ql_syntax::factory::new(build_grammar(kit.clone()), kit)
}

/// Resolve operator names from the same catalog used for checking and lowering.
fn operator_catalog<I>(kit: I) -> impl OperatorCatalogServicePort + Send + Sync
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
    let scalar = ops::compare::concepts::scalar_vm::factory::new(kit.clone(), items);
    ops::compare::factory::new(
        ops::compare::concepts::evaluation_binding::factory::new(scalar, globs, kit.clone()),
        kit,
    )
}

/// Wire checking to the selected document reader and operator catalog.
pub(crate) fn checker<S, I>(reader: S, kit: I) -> impl CheckServicePort
where
    S: RyoQlSyntaxServicePort,
    I: Instruments,
{
    ryo_ryoql::check::factory::new(
        reader,
        CheckCatalogs {
            catalog: build_catalog(kit.clone()),
            operators: operator_catalog(kit.clone()),
            operation_shapes: ryo_ryoql::operation_shapes::factory::new(
                operator_catalog(kit.clone()),
                kit.clone(),
            ),
        },
        InputChecks {
            conditions: ryo_ryoql::kind_conditions::factory::new(kit.clone()),
            inputs: ryo_ryoql::observation_inputs::factory::new(kit.clone()),
            validation: ryo_ryoql::validation::factory::new(
                build_catalog(kit.clone()),
                operator_catalog(kit.clone()),
                kit.clone(),
            ),
        },
        ModuleChecks {
            checking: ryo_ryoql::checking::factory::new(kit.clone()),
            expanding: ryo_ryoql::expanding::factory::new(kit.clone()),
            linking: ryo_ryoql::linking::factory::new(kit.clone()),
            rooting: ryo_ryoql::rooting::factory::new(operator_catalog(kit.clone()), kit.clone()),
        },
        CallBinding {
            binding: ryo_ryoql::fragment_binding::factory::new(kit.clone()),
            remapping: ryo_ryoql::remapping::factory::new(kit.clone()),
        },
        kit,
    )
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

/// Bind lowering once to the query's operators, comparisons and recorder.
pub(crate) fn lowering<I>(kit: I) -> impl LowerServicePort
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
        operator_catalog(kit.clone()),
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
        operator_catalog(kit.clone()),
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
fn build_prepare<I, S>(words: impl InternServicePort, kit: I) -> impl PrepareServicePort
where
    I: Instruments,
    S: WorkerTablesServicePort,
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
    let kernels = ops::kernels::factory::new::<S, _, _, _>(
        kit.clone(),
        recipes,
        build_execution(kit.clone(), words.clone()),
    );
    ops::prepare::factory::new(
        graph_binding::factory::new(
            kernels,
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

/// Assembles the operator prefix evaluator sharing `lookup`.
fn build_prefix<I, L>(kit: I, lookup: L) -> impl PrefixServicePort
where
    I: Instruments,
    L: TreeLookupServicePort,
{
    let codec = move |instruments: I| build_plan_snapshots(instruments);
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
    ops::factory::new(kit, codec, prefix).prefix()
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

/// Assembles operator kernel execution policies bound to `kit` and hoisted `words`.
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

/// Assembles an operator plan runner reusing hoisted `words` and `prefix` evaluators.
fn runner_with_prefix<S, W, I, P>(store: S, words: W, prefix: P, kit: I) -> impl RunServicePort<S>
where
    S: WorkerTablesServicePort,
    W: InternServicePort,
    I: Instruments,
    P: PrefixServicePort,
{
    let eval = {
        let items = ops::scalar_selection::factory::new(kit.clone());
        let patterns = ops::compare::concepts::glob_pattern::factory::new(kit.clone());
        let globs = ops::compare::concepts::glob_matching::factory::new(kit.clone(), patterns);
        let scalar = ops::compare::concepts::scalar_vm::factory::new(kit.clone(), items);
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

/// Assembles the file screen service bound to hoisted `words` and `kit`.
fn build_screen<W, I>(words: W, kit: I) -> impl ScreenServicePort
where
    W: InternServicePort,
    I: Instruments,
{
    let ex_svc = exact::factory::new(
        build_catalog(kit.clone()),
        operator_catalog(kit.clone()),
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

/// Assembles the RyoQL parser service sharing `reader`.
fn build_parse<S, I>(reader: S, kit: I) -> impl ParseServicePort
where
    S: RyoQlSyntaxServicePort,
    I: Instruments,
{
    ryo_ryoql::factory::new(reader, kit)
}

/// Assembles the shared program loader service over hoisted `reader`, `lower`, and `words`.
fn build_load<S, L, W, I, Store>(reader: S, lower: L, words: W, kit: I) -> impl LoadServicePort
where
    S: RyoQlSyntaxServicePort + 'static,
    L: LowerServicePort + 'static,
    W: InternServicePort<Instruments = I>,
    I: Instruments,
    Store: WorkerTablesServicePort,
{
    let parser = catalog_parse::factory::new(build_parse(reader, kit.clone()), kit.clone());
    let adm = admission::factory::new(build_catalog(kit.clone()), kit.clone());
    let asm = assembly::factory::new(
        lower,
        logical_program::factory::new(kit.clone()),
        build_prepare::<I, Store>(words.clone(), kit.clone()),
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

/// Assembles the program snapshot service over hoisted `words`.
fn build_program_snapshots<W, I>(
    words: W,
    kit: I,
) -> impl ProgramSnapshotServicePort<Instruments = I> + Send + Sync + Clone
where
    W: InternServicePort<Instruments = I>,
    I: Instruments,
{
    let plans = build_plan_snapshots(kit.clone());
    ryo_programs::factory::new(kit.clone(), move || {
        ryo_programs::program_snapshot::factory::new(plans, words, kit)
    })
    .snapshots()
}

/// Assembles the per-file program binder over hoisted `lower` and `words`.
fn build_binder<L, W, I, Store>(lower: L, words: W, kit: I) -> impl BindServicePort
where
    L: LowerServicePort + 'static,
    W: InternServicePort<Instruments = I>,
    I: Instruments,
    Store: WorkerTablesServicePort,
{
    ryo_programs::bind::factory::new(
        lower,
        logical_program::factory::new(kit.clone()),
        build_prepare::<I, Store>(words.clone(), kit.clone()),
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

/// Builds a `project_writing` service from [`ProjectSourceParts`] without capturing outer generics.
fn make_project_writing<L, F, Cat, Sym, D, I>(
    parts: &ProjectSourceParts<L, F, Cat, Sym, D>,
    kit_inner: I,
) -> impl ProjectWritingServicePort<Kit = I> + use<L, F, Cat, Sym, D, I>
where
    F: TablesServicePort + Send + Sync + 'static,
    Cat: CatalogServicePort + Send + Sync + 'static,
    Sym: SymbolTableServicePort + Send + Sync + 'static,
    D: InternServicePort<Instruments = I> + 'static,
    I: Instruments,
{
    project_writing::factory::new(
        Arc::clone(&parts.catalog),
        Arc::clone(&parts.symbols),
        parts.dictionaries.clone(),
        kit_inner,
    )
}

/// Whether a query attribution points to the root query or an imported/traced module.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum OriginScope {
    /// Attribution points directly to the root query with no call trace.
    Root,
    /// Attribution points to an imported module or carries a non-empty call trace.
    External,
}

/// Classifies whether `origin` points to an imported module or carries a non-empty trace.
fn origin_scope(origin: &QueryOrigin) -> OriginScope {
    if origin.source_id.as_ref() != ROOT_SOURCE_ID || !origin.trace.as_ref().is_empty() {
        OriginScope::External
    } else {
        OriginScope::Root
    }
}

/// Builds the refusal callback directly over `validator` without capturing outer generics.
pub(crate) fn make_refusal_fn<V>(
    validator: V,
) -> impl Fn(&CoreRyoQlQuery, &[HostedRelation]) -> RefusalAttribution + Send + Sync
where
    V: ValidateUseCase,
{
    move |query: &CoreRyoQlQuery, hosted: &[HostedRelation]| {
        let root_len = <&str>::from(QueryView::from(query)).len();
        let whole = QuerySpan {
            start: ByteOffset::from(0_usize),
            end: ByteOffset::from(root_len),
        };
        let request = CoreValidateRequest {
            text: query.clone(),
            hosted: hosted.to_vec(),
            observations: Vec::new(),
            named: Vec::new(),
        };
        match validator.validate(request) {
            Ok(_) => RefusalAttribution::Unspanned,
            Err(CoreValidateError::Refused { error }) => RefusalAttribution::Spanned(error),
            Err(CoreValidateError::Uncompilable { error }) => {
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
                RefusalAttribution::Spanned(RefusedQuery::from(diagnostic))
            }
            Err(CoreValidateError::UnknownKind {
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
                RefusalAttribution::Spanned(RefusedQuery::from(diagnostic))
            }
        }
    }
}

/// Builds the headings callback directly over `check`, `lower`, and pre-computed `named` schemas.
pub(crate) fn make_headings_fn<C, L>(
    check: C,
    lower: L,
    named: Vec<NamedRelationSchema>,
) -> impl Fn(&CoreRyoQlQuery) -> Result<Vec<ColumnName>, QueryDiagnostic> + Send + Sync
where
    C: CheckServicePort,
    L: LowerServicePort,
{
    move |query: &CoreRyoQlQuery| {
        let root_text: &str = QueryView::from(query).into();
        if root_text.trim().is_empty() {
            return Err(QueryDiagnostic::from(String::from(
                BLANK_ROOT_HEADING_MESSAGE,
            )));
        }
        let checked = check
            .check(RyoQlCheckRequest {
                text: query.clone(),
                hosted: Vec::new(),
                observations: Vec::new(),
                named: named.clone(),
            })
            .map_err(|err| QueryDiagnostic::from(RefusedQuery::from(err).to_string()))?;
        let judged = lower
            .judge(&checked, &KindVocabularies(Vec::new()))
            .map_err(|err| match err {
                PlanError::Refused(check_err) => {
                    QueryDiagnostic::from(RefusedQuery::from(check_err).to_string())
                }
                other @ (PlanError::Admission { .. }
                | PlanError::MissingEmit
                | PlanError::UnknownKind(_)
                | PlanError::UnknownField(_)
                | PlanError::Unplanned(_)
                | PlanError::UnplannedPack(_)) => QueryDiagnostic::from(other.to_string()),
            })?;
        Ok(judged.headings)
    }
}

/// A session constructor retaining one copy of the worker pools and lookup spares.
/// Only the completed workflow crosses this boundary. Intermediate engine types
/// stay local to the constructor.
struct HoistedServicesFactory<F>(F);

/// Build one root-specific query against the shared session.
trait WorkflowFactoryServicePort<H>: Send + Sync {
    /// Workflow shared by lazy disk, given and skip-specific handles.
    type Workflow: QueryUseCase + 'static;
    /// Bind a root policy and heading resolver.
    fn bind(
        &self,
        config: QueryConfig,
        mode: MissingProbeMode,
        headings: QueryHeadingsSelection<H>,
    ) -> Self::Workflow;
}

impl<F, H, U> WorkflowFactoryServicePort<H> for HoistedServicesFactory<F>
where
    F: Fn(QueryConfig, MissingProbeMode, QueryHeadingsSelection<H>) -> U + Send + Sync,
    U: QueryUseCase + 'static,
{
    type Workflow = U;
    fn bind(
        &self,
        config: QueryConfig,
        mode: MissingProbeMode,
        headings: QueryHeadingsSelection<H>,
    ) -> U {
        (self.0)(config, mode, headings)
    }
}

/// Monomorphic heap-allocated [`QueryUseCase`] wrapper (static dispatch) keeping
/// session handles (`Linter`, `Runner`, `CacheAdapter`) pointer-sized on caller stacks.
struct BoxedQueryUseCaseImpl<U>(Box<U>);

impl<U> QueryUseCase for BoxedQueryUseCaseImpl<U>
where
    U: QueryUseCase,
{
    fn query(&self, request: BatchQueryRequest) -> Result<CoreQueryReport, CoreQueryError> {
        self.0.query(request)
    }

    fn query_batch(&self, requests: BatchQueryRequests) -> BatchQueryOutcomes<QueryError> {
        self.0.query_batch(requests)
    }

    fn query_batch_with_tally(
        &self,
        requests: BatchQueryRequests,
    ) -> QueryBatchReport<CoreQueryError> {
        self.0.query_batch_with_tally(requests)
    }

    fn rows(&self, request: CoreRunRequest) -> Result<CoreRunReport, CoreQueryError> {
        self.0.rows(request)
    }

    fn check_budget(&self) -> Result<BudgetCheck, CoreQueryError> {
        self.0.check_budget()
    }

    fn session_report(&self) -> SessionReportOutput {
        self.0.session_report()
    }

    fn cache_read(&self) -> Result<QueryCacheSnapshot, CoreQueryError> {
        self.0.cache_read()
    }

    fn cache_keep(&self, scopes: QueryKeptScopes) -> Result<QueryCacheKeepOutcome, CoreQueryError> {
        self.0.cache_keep(scopes)
    }

    fn cache_build_identity(&self) -> Result<QueryBuildIdentity, CoreQueryError> {
        self.0.cache_build_identity()
    }

    fn verify_scheduler(&self) -> Result<(), CoreQueryError> {
        self.0.verify_scheduler()
    }
}

/// Lazily initialized [`QueryUseCase`] wrapper so `Corpus::Given` never spawns a second Rayon
/// pool on disk-only `Linter`s while still keeping `GivenOnly` 100% isolated from physical disk.
struct LazyQueryUseCaseImpl<F, U> {
    /// Builder invoked at most once on first use.
    build: F,
    /// Cached initialized workflow instance (lock released prior to dispatch).
    cell: Mutex<Option<Arc<U>>>,
}

impl<F, U> LazyQueryUseCaseImpl<F, U>
where
    F: Fn() -> U + Send + Sync,
    U: QueryUseCase,
{
    /// Wraps `build` in an uninitialized mutex-guarded slot.
    const fn new(build: F) -> Self {
        Self {
            build,
            cell: Mutex::new(None),
        }
    }

    /// Returns the lazily initialized workflow (serialized strictly once under concurrency, with
    /// the mutex guard released immediately before workflow execution).
    fn get(&self) -> Arc<U> {
        let mut guard = self.cell.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(existing) = guard.as_ref() {
            return Arc::clone(existing);
        }
        let created = Arc::new((self.build)());
        *guard = Some(Arc::clone(&created));
        created
    }
}

impl<F, U> QueryUseCase for LazyQueryUseCaseImpl<F, U>
where
    F: Fn() -> U + Send + Sync,
    U: QueryUseCase,
{
    fn query(&self, request: BatchQueryRequest) -> Result<CoreQueryReport, CoreQueryError> {
        self.get().query(request)
    }

    fn query_batch(&self, requests: BatchQueryRequests) -> BatchQueryOutcomes<QueryError> {
        self.get().query_batch(requests)
    }

    fn query_batch_with_tally(
        &self,
        requests: BatchQueryRequests,
    ) -> QueryBatchReport<CoreQueryError> {
        self.get().query_batch_with_tally(requests)
    }

    fn rows(&self, request: CoreRunRequest) -> Result<CoreRunReport, CoreQueryError> {
        self.get().rows(request)
    }

    fn check_budget(&self) -> Result<BudgetCheck, CoreQueryError> {
        self.get().check_budget()
    }

    fn session_report(&self) -> SessionReportOutput {
        self.get().session_report()
    }

    fn cache_read(&self) -> Result<QueryCacheSnapshot, CoreQueryError> {
        self.get().cache_read()
    }

    fn cache_keep(&self, scopes: QueryKeptScopes) -> Result<QueryCacheKeepOutcome, CoreQueryError> {
        self.get().cache_keep(scopes)
    }

    fn cache_build_identity(&self) -> Result<QueryBuildIdentity, CoreQueryError> {
        self.get().cache_build_identity()
    }

    fn verify_scheduler(&self) -> Result<(), CoreQueryError> {
        self.get().verify_scheduler()
    }
}

/// The table family used by one registration bundle. All workers share its spare pools.
struct SharedTables<T, W> {
    /// Tables and prefix matcher used by the worker.
    worker: W,
    /// Row keys and lookup spare pools.
    table: T,
}

/// Worker storage and prefix matching.
struct WorkerStorage<S, P> {
    /// Worker-local stores backed by the session column pool.
    stores: Arc<S>,
    /// Prefix matcher backed by the same tree lookup as the providers.
    prefix: P,
}

/// A language-independent set of worker resources.
struct WorkerResourcesService<Factories, Tables> {
    /// Registration-time dictionary, tree and symbol factories.
    factories: Factories,
    /// Session-local storage.
    tables: Tables,
}

/// Borrow the registered worker factories and compatible table family together.
trait WorkerResourcesServicePort<I>: Send + Sync + 'static {
    /// Dictionary service shared by parser and evaluator.
    type Words: InternServicePort<Instruments = I> + 'static;
    /// Tree lookup and location services.
    type Trees: TreesServicePort;
    /// Shared symbol interning.
    type Symbols: SymbolTableServicePort + Clone + Send + Sync + 'static;
    /// Column and row operations.
    type Table: TableServicePort + 'static;
    /// Worker-local stores.
    type Stores: TablesServicePort + Clone + Send + Sync + 'static;
    /// Shared matcher.
    type Prefix: PrefixServicePort + 'static;
    /// Provider factories chosen at registration.
    fn factories(&self) -> &WorkerFactories<Self::Trees, WorkerNames<Self::Words, Self::Symbols>>;
    /// Session pools created once for all roots.
    fn tables(&self) -> &SharedTables<Self::Table, WorkerStorage<Self::Stores, Self::Prefix>>;
}
impl<I, Tr, W, Sy, T, S, P> WorkerResourcesServicePort<I>
    for WorkerResourcesService<
        WorkerFactories<Tr, WorkerNames<W, Sy>>,
        SharedTables<T, WorkerStorage<S, P>>,
    >
where
    I: Instruments,
    Tr: TreesServicePort,
    W: InternServicePort<Instruments = I> + 'static,
    Sy: SymbolTableServicePort + Clone + Send + Sync + 'static,
    T: TableServicePort + 'static,
    S: TablesServicePort + Clone + Send + Sync + 'static,
    P: PrefixServicePort + 'static,
{
    type Words = W;
    type Trees = Tr;
    type Symbols = Sy;
    type Table = T;
    type Stores = S;
    type Prefix = P;
    fn factories(&self) -> &WorkerFactories<Tr, WorkerNames<W, Sy>> {
        &self.factories
    }
    fn tables(&self) -> &SharedTables<T, WorkerStorage<S, P>> {
        &self.tables
    }
}

/// File-local composition depends only on session storage and instrumentation.
struct SdkScan<I, R> {
    /// Measurement kit.
    kit: I,
    /// Shared pools and provider-independent resources.
    resources: R,
}

impl<I, R> SdkScan<I, R>
where
    I: Instruments,
    R: WorkerResourcesServicePort<I>,
{
    /// Bind query loading to the exact store family used for execution.
    fn loader(&self) -> impl LoadServicePort + use<I, R> {
        let kit = self.kit.clone();
        build_load::<_, _, _, _, <R::Stores as TablesServicePort>::Store>(
            syntax(kit.clone()),
            lowering(kit.clone()),
            self.resources.factories().names.dictionaries.clone(),
            kit,
        )
    }

    /// Build the visit and lend sides around one set of inputs and vocabulary.
    fn file_services(
        &self,
    ) -> FileServices<
        impl FileVisitServicePort<R::Stores, Locate: Clone + Send + Sync> + use<I, R>,
        impl FileLendServicePort<<R::Stores as TablesServicePort>::Store, I> + use<I, R>,
    > {
        let workers = self.resources.factories();
        let tables = self.resources.tables();
        let kit = self.kit.clone();
        let tbl = tables.table.clone();
        let stores = (*tables.worker.stores).clone();
        let prefix = tables.worker.prefix.clone();
        let binder = build_binder::<_, _, _, <R::Stores as TablesServicePort>::Store>(
            lowering(kit.clone()),
            workers.names.dictionaries.clone(),
            kit.clone(),
        );
        let words = &workers.names.dictionaries;
        let tree_svc = &workers.trees;
        let syms = &workers.names.symbols;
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
        let visit_words = words.clone();
        let visit_kit = kit.clone();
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
            move |store| {
                runner_with_prefix(
                    store,
                    visit_words.clone(),
                    prefix.clone(),
                    visit_kit.clone(),
                )
            },
            kit.clone(),
        );
        let pass = screening_pass::factory::new(
            build_screen(words.clone(), kit.clone()),
            syms.clone(),
            projection(),
            upfront(),
            kit.clone(),
        );
        let eval_upfront = upfront();
        let nodes = rule_eval::factory::new(
            ryo_engine::answers::factory::new(kit.clone()),
            ryo_engine::completeness::factory::new(kit.clone()),
            operator_catalog(kit.clone()),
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
            syms.clone(),
            kit,
        );

        FileServices { visit, lend }
    }
}

/// The paired scan collaborators use the same store family.
struct FileServices<V, L> {
    /// Visits each file once per worker.
    visit: V,
    /// Lends the parallel file-evaluation inputs.
    lend: L,
}
/// Related project operations share their catalog.
struct ProjectServices<A, T> {
    /// Collection and population for one project.
    inputs: A,
    /// Catalog shared with the evaluator.
    cat: Arc<T>,
}

/// Bound project reader and population writer.
struct ProjectCollection<P, C> {
    /// Populates the project before evaluation.
    population_svc: P,
    /// Collects cross-file inputs.
    project_collect: C,
}
/// Language boundary paired with the session worker resources.
struct ProjectInputs<'a, L, R> {
    /// Shared language registry.
    language: Arc<L>,
    /// Session dictionaries, tables, and symbols.
    resources: &'a R,
}
/// Build the project services at the language boundary.
struct SdkCrossFile<I, L> {
    /// Shared language and store family.
    inputs: L,
    /// Measurement kit.
    kit: I,
}
impl<I, L, R> SdkCrossFile<I, ProjectInputs<'_, L, R>>
where
    I: Instruments,
    L: LanguagePortServicePort<Instruments = I> + 'static,
    R: WorkerResourcesServicePort<I>,
{
    /// Share writers, symbols and vocabulary across population and project collection.
    fn projects(
        &self,
        missing_mode: MissingProbeMode,
    ) -> ProjectServices<
        ProjectCollection<
            impl PopulationServicePort<Instruments = I> + Send + Sync + use<I, L, R>,
            impl ProjectCollectServicePort + use<I, L, R>,
        >,
        impl CatalogServicePort + Send + Sync + use<I, L, R>,
    > {
        let cat = Arc::new(build_catalog(self.kit.clone()));
        let resources = self.inputs.resources;
        let workers = resources.factories();
        let stores = &resources.tables().worker.stores;
        let kit = self.kit.clone();
        let language = Arc::clone(&self.inputs.language);
        let words = &workers.names.dictionaries;
        let syms = Arc::new(workers.names.symbols.clone());
        let writers = project_writing::factory::new(
            Arc::clone(&cat),
            Arc::clone(&syms),
            words.clone(),
            kit.clone(),
        );
        let missing = match missing_mode {
            MissingProbeMode::Disk => MissingContributionService::disk(),
            MissingProbeMode::GivenOnly => MissingContributionService::given_only(),
        };
        let project_collect = project_collect::factory::new(
            Arc::clone(&language),
            missing,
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
                    language,
                    stores: Arc::clone(stores),
                    catalog: Arc::clone(&cat),
                    symbols: syms,
                    dictionaries: words.clone(),
                },
            },
            make_project_writing,
            kit.clone(),
        );

        ProjectServices {
            inputs: ProjectCollection {
                population_svc,
                project_collect,
            },
            cat,
        }
    }
}
/// Select pools once and leave their concrete types local to the SDK.
fn hoist<Words, Tr, Sy, W, P, K, Hd>(
    workers: WorkerFactories<Tr, WorkerNames<Words, Sy>>,
    linked: Languages<W, P>,
    kit: K,
) -> impl WorkflowFactoryServicePort<Hd> + 'static
where
    Words: InternServicePort<Instruments = K> + 'static,
    Tr: TreesServicePort,
    Sy: SymbolTableServicePort + Clone + Send + Sync + 'static,
    W: WalkEngineServicePort + 'static,
    P: LinkedServicePort + 'static,
    K: Instruments,
    Hd: Fn(&CoreRyoQlQuery) -> Result<Vec<ColumnName>, QueryDiagnostic> + Send + Sync + 'static,
{
    let table = build_table(kit.clone());
    let stores = Arc::new(build_stores(kit.clone(), table.clone()));
    let prefix = build_prefix(kit.clone(), workers.trees.lookup().clone());
    let scan = SdkScan {
        kit,
        resources: WorkerResourcesService {
            factories: workers,
            tables: SharedTables {
                table,
                worker: WorkerStorage { stores, prefix },
            },
        },
    };
    workflow_factory(scan, linked)
}

/// Use the same language connections for refusal attribution and evaluation.
fn language_refusal<W, P, K>(
    linked: Languages<W, P>,
    kit: K,
) -> impl Fn(&CoreRyoQlQuery, &[HostedRelation]) -> RefusalAttribution + Send + Sync + 'static
where
    W: WalkEngineServicePort + 'static,
    P: LinkedServicePort + 'static,
    K: Instruments,
{
    let validator = ryo_validate::factory::new(
        checker(syntax(kit.clone()), kit.clone()),
        lowering(kit.clone()),
        build_language_port(linked, kit.clone()),
        kit,
    );
    make_refusal_fn(validator)
}
/// Build root-specific workflows without exposing the engine graph to the caller.
fn workflow_factory<K, R, W, P, Hd>(
    scan: SdkScan<K, R>,
    linked: Languages<W, P>,
) -> impl WorkflowFactoryServicePort<Hd> + 'static
where
    R: WorkerResourcesServicePort<K>,
    W: WalkEngineServicePort + 'static,
    P: LinkedServicePort + 'static,
    K: Instruments,
    Hd: Fn(&CoreRyoQlQuery) -> Result<Vec<ColumnName>, QueryDiagnostic> + Send + Sync + 'static,
{
    let snapshots = build_program_snapshots(
        scan.resources.factories().names.dictionaries.clone(),
        scan.kit.clone(),
    );
    HoistedServicesFactory(move |config, missing_mode, headings| {
        let workers = scan.resources.factories();
        let tables = scan.resources.tables();
        let stores = &tables.worker.stores;
        let tbl = &tables.table;
        let kit = scan.kit.clone();
        let language_port = build_language_port(linked.clone(), kit.clone());
        let project = SdkCrossFile {
            inputs: ProjectInputs {
                language: Arc::new(build_language_port(linked.clone(), kit.clone())),
                resources: &scan.resources,
            },
            kit: kit.clone(),
        };
        let openers = WholeFileOpenersService::from_shared(Arc::clone(&project.inputs.language));
        let load = scan.loader();
        let files = scan.file_services();
        let words = &workers.names.dictionaries;
        let tree_svc = workers.trees.clone();
        let services = project.projects(missing_mode);
        let cat = services.cat;
        let ops = Arc::new(operator_catalog(kit.clone()));
        let framing_build = || {
            framing::factory::new(
                Arc::clone(&cat),
                joined::factory::new(Arc::clone(&cat), words.clone(), kit.clone()),
                readiness::factory::new(Arc::clone(&cat), Arc::clone(&ops), kit.clone()),
                last_reader::factory::new(kit.clone()),
                file_relations::factory::new(words.clone(), tbl.clone(), kit.clone()),
                kit.clone(),
            )
        };
        let locate = tree_svc.locate();
        let evaluate_services = EvaluationServices {
            stores: Arc::clone(stores),
            answers: ryo_engine::answers::factory::new(kit.clone()),
            framing: framing_build(),
            readiness: readiness::factory::new(Arc::clone(&cat), Arc::clone(&ops), kit.clone()),
            repeats: repeats::factory::new(Arc::clone(&cat), kit.clone()),
        };
        let classifier = ryo_engine::completeness::factory::new(kit.clone());
        let refusal = language_refusal(linked.clone(), kit.clone());
        let cf_words = workers.names.dictionaries.clone();
        let cf_prefix = tables.worker.prefix.clone();
        let cf_kit = kit.clone();
        BoxedQueryUseCaseImpl(Box::new(ryo_query::factory::new(
            file_inputs(
                files,
                openers,
                services.inputs.population_svc,
                workers.names.dictionaries.clone(),
                language_port,
                load,
                snapshots.clone(),
            ),
            project_inputs(
                Arc::clone(stores),
                carry::factory::new(
                    kit.clone(),
                    words.clone(),
                    packing::factory::new(kit.clone()),
                ),
                services.inputs.project_collect,
                framing_build(),
                last_reader::factory::new(kit.clone()),
            ),
            QueryEvaluateWiring {
                engine: QueryEvaluation {
                    services: evaluate_services,
                    completeness: CompletenessParts {
                        runner: move |store| {
                            runner_with_prefix(
                                store,
                                cf_words.clone(),
                                cf_prefix.clone(),
                                cf_kit.clone(),
                            )
                        },
                        classifier,
                        operators: ops,
                    },
                },
                source: QueryLocations {
                    locate,
                    trees: tree_svc,
                },
            },
            config,
            RefusalSelection::Custom(refusal),
            headings,
            kit,
        )))
    })
}

/// Bind only the selected store. The first access resolves the build identity.
fn open_store(
    spec: CacheStoreSpec,
    kit: impl Instruments,
) -> CacheAdapter<impl CacheEntryServicePort> {
    let store = spec.cache_selection();
    CacheAdapter {
        entry: cache_composition::build(spec, store, kit),
    }
}

/// Verifies `selection` by dispatching a real probe through `ryo_query`'s `verify_scheduler()`.
fn verify_scheduler_with<I>(selection: &SchedulerSelection, kit: I) -> Result<(), SchedulerError>
where
    I: Instruments,
{
    selection.clone().verify_scheduler(kit).map_err(|err| {
        if let SchedulerSelection::Unavailable(expected) = selection {
            return SchedulerError {
                reason: expected.clone(),
            };
        }
        let reason = match err {
            CoreQueryError::Execution { reason } | CoreQueryError::Io { reason, .. } => {
                QueryDiagnostic::from(reason)
            }
            other @ (CoreQueryError::DuplicateHostRelation { .. }
            | CoreQueryError::HostCellKind { .. }
            | CoreQueryError::HostRowWidth { .. }
            | CoreQueryError::Language { .. }
            | CoreQueryError::MemoryBudgetExceeded { .. }
            | CoreQueryError::MissingParameter { .. }
            | CoreQueryError::ObservationBindings { .. }
            | CoreQueryError::PathNotText { .. }
            | CoreQueryError::Query { .. }
            | CoreQueryError::Rule { .. }
            | CoreQueryError::SourceLanguage { .. }
            | CoreQueryError::Unrunnable { .. }) => QueryDiagnostic::from(other.to_string()),
        };
        SchedulerError { reason }
    })
}

/// Settings common to each root bound during a lint session.
struct LinterWorkflowTemplate<B> {
    /// Reusable workflow constructor.
    hoisted: B,
    /// Static language skip directories.
    language_skips: Arc<[FilePath]>,
    /// Selected findings cache policy.
    cache: CacheSelection,
    /// Selected `.ryopack` policy.
    pack_cache: PackCacheSelection,
    /// Resident-memory budget selection.
    memory: MemorySelection,
    /// Selected worker scheduler.
    scheduler: SchedulerSelection,
    /// Closed-project worker cap.
    closed_workers: ClosedWorkersLimit,
    /// Workflow session report selection.
    session_report: SessionReportSelection,
}

impl<B> LinterWorkflowTemplate<B>
where
    B: WorkflowFactoryServicePort<fn(&CoreRyoQlQuery) -> Result<Vec<ColumnName>, QueryDiagnostic>>,
{
    /// Builds a `DynamicDisk` workflow with optional extra root-relative cache skip directory.
    fn build_disk(&self, extra_skip: Option<FilePath>) -> B::Workflow {
        let mut skipped_directories: Vec<FilePath> = self.language_skips.as_ref().to_vec();
        if let Some(extra) = extra_skip
            && !skipped_directories.contains(&extra)
        {
            skipped_directories.push(extra);
        }
        let config = QueryConfig {
            cache: self.cache.clone(),
            corpus: CorpusSelection::DynamicDisk {
                beside: Vec::new(),
                skipped_directories,
            },
            pack_cache: self.pack_cache.clone(),
            memory: self.memory.clone(),
            scheduler: self.scheduler.clone(),
            closed_workers: self.closed_workers,
            session_report: self.session_report,
            row_keeping: RowKeeping::OnePerKey,
            unclaimed: UnclaimedFiles::Ignore,
        };
        self.hoisted.bind(
            config,
            MissingProbeMode::Disk,
            QueryHeadingsSelection::from(EmptyHeadings),
        )
    }

    /// Builds a zero-disk-I/O `Corpus::Given` workflow. Never inherits file-backed findings or
    /// `.ryopack` caches so `Corpus::Given` performs zero physical disk I/O even when the caller
    /// configured `CacheAdapter::at(dir)`.
    fn build_given(&self) -> B::Workflow {
        let given_cache = match &self.cache {
            CacheSelection::Memory => CacheSelection::Memory,
            CacheSelection::Discard
            | CacheSelection::FileRunning { .. }
            | CacheSelection::FileExplicit { .. }
            | CacheSelection::FileUnavailable { .. } => CacheSelection::Discard,
        };
        let config = QueryConfig {
            cache: given_cache,
            corpus: CorpusSelection::Memory {
                files: Vec::new(),
                inventory: GivenProjectInventory::default(),
            },
            pack_cache: PackCacheSelection::Disabled,
            memory: self.memory.clone(),
            scheduler: self.scheduler.clone(),
            closed_workers: self.closed_workers,
            session_report: self.session_report,
            row_keeping: RowKeeping::OnePerKey,
            unclaimed: UnclaimedFiles::Ignore,
        };
        self.hoisted.bind(
            config,
            MissingProbeMode::GivenOnly,
            QueryHeadingsSelection::from(EmptyHeadings),
        )
    }
}

/// Builds a full production [`Linter`] once, emitting `sdk.linter.new` around composition.
fn linter_with_memory<K, PK, C, R, Words, Trees, Syms, W, P>(
    languages: RegisteredLanguages<K, Trees, Words, Syms, LanguageConnection<W, P>>,
    pool: WorkerPool<PK>,
    memory: MemorySelection,
    cache: C,
    report: R,
) -> Linter<impl LintEntryServicePort>
where
    K: Instruments,
    C: CacheEntryServicePort + 'static,
    R: ReportEntryServicePort + 'static,
    Words: InternServicePort<Instruments = K> + 'static,
    Trees: TreesServicePort,
    Syms: SymbolTableServicePort + Clone + Send + Sync + 'static,
    W: WalkEngineServicePort + 'static,
    P: LinkedServicePort + 'static,
{
    let kit = languages.provider.kit;
    let start = kit.enter(LintPoint::Registration.into());
    let linked = Languages(languages.connections);
    let language_skips = language_skips_of(&linked, kit.clone());
    let cache_selection = cache.cache_selection();
    let pack_cache_selection = cache.pack_cache_selection();
    let pool_workers = QueryWorkers(u32::from(pool.workers));
    let closed_workers = if cache.closed_workers(pool_workers) == QueryWorkers(1_u32) {
        ClosedWorkersLimit::Capped(QueryWorkers(1_u32))
    } else {
        ClosedWorkersLimit::SchedulerWidth
    };
    let scheduler = pool.selection;
    let session_report = report.session_report_selection();
    let hoisted = hoist(languages.provider.workers, linked, kit.clone());
    let template = Arc::new(LinterWorkflowTemplate {
        hoisted,
        language_skips,
        cache: cache_selection,
        pack_cache: pack_cache_selection,
        memory,
        scheduler,
        closed_workers,
        session_report,
    });
    let disk_template = Arc::clone(&template);
    let default_disk = LazyQueryUseCaseImpl::new(move || disk_template.build_disk(None));
    let given_template = Arc::clone(&template);
    let given_use_case = LazyQueryUseCaseImpl::new(move || given_template.build_given());
    let skip_template = Arc::clone(&template);
    let rooted = SdkQueryUseCaseImpl::new(
        default_disk,
        given_use_case,
        cache,
        move |skip_path: FilePath| skip_template.build_disk(Some(skip_path)),
        report,
    );
    kit.leave(start, &[]);
    Linter {
        inner: lint::composition::build(rooted, kit),
    }
}

/// Builds a composed [`Runner`] over an injected [`MemorySelection`] with ONE reusable
/// `DynamicDisk` workflow sharing one Rayon pool and one single-probe memory budget across all runs.
pub(crate) fn runner_with_memory<K, PK, Words, Trees, Syms, W, P>(
    languages: RegisteredLanguages<K, Trees, Words, Syms, LanguageConnection<W, P>>,
    pool: WorkerPool<PK>,
    memory: MemorySelection,
) -> Runner<impl RunEntryServicePort>
where
    K: Instruments,
    Words: InternServicePort<Instruments = K> + 'static,
    Trees: TreesServicePort,
    Syms: SymbolTableServicePort + Clone + Send + Sync + 'static,
    W: WalkEngineServicePort + 'static,
    P: LinkedServicePort + 'static,
{
    let kit = languages.provider.kit;
    let linked = Languages(languages.connections);
    let language_skips = language_skips_of(&linked, kit.clone());
    let declared: Vec<DeclaredLanguage<'_>> = linked
        .0
        .iter()
        .map(|entry| {
            let reg = entry.as_ref();
            DeclaredLanguage {
                name: &reg.identity.name,
                relations: reg.walk.named_declarations(),
            }
        })
        .collect();
    let named = query_types::collect_declared_relations(&declared);
    let hoisted = hoist(languages.provider.workers, linked, kit.clone());
    let inner = named.map(|decls| {
        let headings_fn = make_headings_fn(
            checker(syntax(kit.clone()), kit.clone()),
            lowering(kit.clone()),
            decls,
        );
        let config = QueryConfig {
            cache: CacheSelection::Discard,
            corpus: CorpusSelection::DynamicDisk {
                beside: Vec::new(),
                skipped_directories: language_skips.as_ref().to_vec(),
            },
            pack_cache: PackCacheSelection::Disabled,
            memory,
            scheduler: pool.selection,
            closed_workers: ClosedWorkersLimit::SchedulerWidth,
            session_report: SessionReportSelection::Off,
            row_keeping: RowKeeping::EveryRow,
            unclaimed: UnclaimedFiles::Report,
        };
        hoisted.bind(
            config,
            MissingProbeMode::Disk,
            QueryHeadingsSelection::Custom(headings_fn),
        )
    });

    let workflow = RepositoryRowsUseCaseImpl { inner };
    Runner {
        inner: run::composition::build(workflow, kit),
    }
}

/// Marks a parameter read before an uninhabited `match *self {}` divergence.
const fn mark_read<T>(_value: &T) {}

/// Uninhabited walk engine type for an empty `LanguageRegistrations` bundle.
#[derive(Clone, Copy, Debug)]
enum NoWalkService {}

/// Uninhabited per-worker reader paired with [`NoWalkService`].
#[derive(Clone, Copy, Debug)]
enum NoReader {}

/// Uninhabited visit session paired with [`NoReader`].
struct NoVisitService<'a, C> {
    /// Proof of uninhabitability.
    never: Infallible,
    /// Lifetime and consumer marker.
    _marker: PhantomData<&'a mut C>,
}

impl<C> Debug for NoVisitService<'_, C> {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        mark_read(&f);
        match self.never {}
    }
}

impl<'a, C: NumberedConsumerServicePort + 'a> From<(&'a mut NoReader, &'a mut C)>
    for NoVisitService<'a, C>
{
    fn from((reader, consumer): (&'a mut NoReader, &'a mut C)) -> Self {
        mark_read(&consumer);
        match *reader {}
    }
}

impl<C: NumberedConsumerServicePort> VisitServicePort for NoVisitService<'_, C> {
    fn visit(&mut self, visit: VisitRequest<'_>, symbols: &mut Symbols) -> Result<(), WalkError> {
        mark_read(&visit);
        mark_read(&symbols);
        match self.never {}
    }
}

impl NumberedReaderServicePort for NoReader {
    fn release_tree(&mut self) {
        match *self {}
    }

    type Session<'a, C>
        = NoVisitService<'a, C>
    where
        Self: 'a,
        C: NumberedConsumerServicePort + 'a;
}

impl WalkEngineServicePort for NoWalkService {
    fn capabilities(&self) -> OptionalCapabilities {
        match *self {}
    }

    fn configuration_identity(&self) -> ParseConfigurationIdentity<'_> {
        match *self {}
    }

    fn coverage(&self, relation: Relation) -> Coverage {
        mark_read(&relation);
        match *self {}
    }

    fn includes_expansions(&self, relation: Relation) -> Expansions {
        mark_read(&relation);
        match *self {}
    }

    fn kind_count(&self) -> Count {
        match *self {}
    }

    fn named_declarations(&self) -> &'static [FileRelation] {
        match *self {}
    }

    type Reader<'a>
        = NoReader
    where
        Self: 'a;

    fn open(&self) -> Self::Reader<'_> {
        match *self {}
    }

    fn fill_demand(&self, relation: Relation) -> FillDemand {
        mark_read(&relation);
        match *self {}
    }

    fn node_id_demand(&self) -> TokenDemand {
        match *self {}
    }

    fn projections(&self) -> &'static [Relation] {
        match *self {}
    }

    fn recognizes(&self, path: SourcePath<'_>) -> Recognition {
        mark_read(&path);
        match *self {}
    }

    fn render_support(&self) -> RenderSupport {
        match *self {}
    }

    fn skips(&self) -> &'static [SkippedDirectory] {
        match *self {}
    }

    fn source_words(&self) -> SourceWords {
        match *self {}
    }

    fn classify_source_words(&self, texts: &[NameText<'_>], out: &mut [WordForm]) {
        mark_read(&texts);
        mark_read(&out);
        match *self {}
    }

    fn spells(&self, kind: KindBits) -> TextCarriage {
        mark_read(&kind);
        match *self {}
    }

    fn unknown_reasons(&self) -> &'static [UnknownName] {
        match *self {}
    }

    fn uses_project(&self) -> ProjectUse {
        match *self {}
    }

    fn vocabulary(&self) -> WalkVocabulary {
        match *self {}
    }
}

/// Uninhabited linked project engine type for an empty `LanguageRegistrations` bundle.
#[derive(Clone, Copy, Debug)]
enum NoProjectService {}

/// Creates an empty typed language connection list backed by uninhabited walk and project engines.
fn empty_connections()
-> Vec<LanguageConnection<impl WalkEngineServicePort + 'static, impl LinkedServicePort + 'static>> {
    let connections: Vec<LanguageConnection<NoWalkService, NoProjectService>> = Vec::new();
    connections
}

impl LinkedServicePort for NoProjectService {
    fn coverage(&self, relation: Relation) -> Coverage {
        mark_read(&relation);
        match *self {}
    }

    fn per_file_support(&self) -> PerFileSupport {
        match *self {}
    }

    fn per_file_relations(&self) -> &'static [Relation] {
        match *self {}
    }

    fn file_entries(
        &self,
        request: &ProjectRequest<'_>,
        file: FileId,
        bytes: &Bytes,
        entries: &mut ProjectEntries,
    ) {
        mark_read(&request);
        mark_read(&file);
        mark_read(&bytes);
        mark_read(&entries);
        match *self {}
    }

    fn file_rows(
        &self,
        request: &ProjectRequest<'_>,
        file: FileId,
        bytes: &Bytes,
        observed: &ObservedEntries,
        symbols: &mut Symbols,
        rows: &mut ProjectFileRows,
    ) -> Result<Resolved, ProjectError> {
        mark_read(&request);
        mark_read(&file);
        mark_read(&bytes);
        mark_read(&observed);
        mark_read(&symbols);
        mark_read(&rows);
        match *self {}
    }

    fn manifest_names(&self) -> &'static [ManifestName] {
        match *self {}
    }

    fn primary_role(&self, path: SourcePath<'_>) -> PrimaryFileRole {
        mark_read(&path);
        match *self {}
    }

    fn project(
        &self,
        request: &ProjectRequest<'_>,
        symbols: &mut Symbols,
        out: &mut ProjectFileRows,
    ) -> Result<Resolved, ProjectError> {
        mark_read(&request);
        mark_read(&symbols);
        mark_read(&out);
        match *self {}
    }

    fn project_entries(&self, request: &ProjectRequest<'_>, entries: &mut ProjectEntries) {
        mark_read(&request);
        mark_read(&entries);
        match *self {}
    }
}

/// Static sum of two concrete [`WalkEngineServicePort`] implementations for
/// heterogeneous multi-language composition.
#[derive(Debug)]
enum EitherWalkService<A, B> {
    /// Previously registered language walk engine(s).
    First(Arc<A>),
    /// Newly added language walk engine.
    Second(Arc<B>),
}

impl<A, B> Clone for EitherWalkService<A, B> {
    fn clone(&self) -> Self {
        match self {
            Self::First(inner) => Self::First(Arc::clone(inner)),
            Self::Second(inner) => Self::Second(Arc::clone(inner)),
        }
    }
}

/// Per-worker reader opened from [`EitherWalkService`].
enum EitherReader<'a, A, B>
where
    A: WalkEngineServicePort + 'a,
    B: WalkEngineServicePort + 'a,
{
    /// Reader opened from the left branch.
    First(A::Reader<'a>),
    /// Reader opened from the right branch.
    Second(B::Reader<'a>),
}

impl<'a, A, B> Debug for EitherReader<'a, A, B>
where
    A: WalkEngineServicePort + 'a,
    B: WalkEngineServicePort + 'a,
{
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        match self {
            Self::First(_) => f.write_str(stringify!(EitherReader::First)),
            Self::Second(_) => f.write_str(stringify!(EitherReader::Second)),
        }
    }
}

/// Active visit session opened from [`EitherReader`].
enum EitherVisitService<A, B> {
    /// Session opened by the first reader.
    First(A),
    /// Session opened by the second reader.
    Second(B),
}
impl<A, B> Debug for EitherVisitService<A, B> {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        match self {
            Self::First(_) => f.write_str(stringify!(EitherVisitService::First)),
            Self::Second(_) => f.write_str(stringify!(EitherVisitService::Second)),
        }
    }
}

impl<'b, 'a, A, B, C> From<(&'b mut EitherReader<'a, A, B>, &'b mut C)>
    for EitherVisitService<
        <A::Reader<'a> as NumberedReaderServicePort>::Session<'b, C>,
        <B::Reader<'a> as NumberedReaderServicePort>::Session<'b, C>,
    >
where
    'a: 'b,
    A: WalkEngineServicePort + 'a,
    B: WalkEngineServicePort + 'a,
    A::Reader<'a>: 'b,
    B::Reader<'a>: 'b,
    C: NumberedConsumerServicePort + 'b,
{
    fn from((reader, consumer): (&'b mut EitherReader<'a, A, B>, &'b mut C)) -> Self {
        match reader {
            EitherReader::First(inner) => Self::First(
                <A::Reader<'a> as NumberedReaderServicePort>::Session::<'b, C>::from((
                    inner, consumer,
                )),
            ),
            EitherReader::Second(inner) => Self::Second(
                <B::Reader<'a> as NumberedReaderServicePort>::Session::<'b, C>::from((
                    inner, consumer,
                )),
            ),
        }
    }
}

impl<A: VisitServicePort, B: VisitServicePort> VisitServicePort for EitherVisitService<A, B> {
    fn visit(&mut self, visit: VisitRequest<'_>, symbols: &mut Symbols) -> Result<(), WalkError> {
        match self {
            Self::First(session) => session.visit(visit, symbols),
            Self::Second(session) => session.visit(visit, symbols),
        }
    }
}

impl<'a, A, B> NumberedReaderServicePort for EitherReader<'a, A, B>
where
    A: WalkEngineServicePort + 'a,
    B: WalkEngineServicePort + 'a,
{
    fn release_tree(&mut self) {
        match self {
            Self::First(reader) => reader.release_tree(),
            Self::Second(reader) => reader.release_tree(),
        }
    }

    type Session<'b, C>
        = EitherVisitService<
        <A::Reader<'a> as NumberedReaderServicePort>::Session<'b, C>,
        <B::Reader<'a> as NumberedReaderServicePort>::Session<'b, C>,
    >
    where
        Self: 'b,
        C: NumberedConsumerServicePort + 'b;
}

impl<A: WalkEngineServicePort, B: WalkEngineServicePort> WalkEngineServicePort
    for EitherWalkService<A, B>
{
    fn capabilities(&self) -> OptionalCapabilities {
        match self {
            Self::First(inner) => inner.capabilities(),
            Self::Second(inner) => inner.capabilities(),
        }
    }

    fn configuration_identity(&self) -> ParseConfigurationIdentity<'_> {
        match self {
            Self::First(inner) => inner.configuration_identity(),
            Self::Second(inner) => inner.configuration_identity(),
        }
    }

    fn coverage(&self, relation: Relation) -> Coverage {
        match self {
            Self::First(inner) => inner.coverage(relation),
            Self::Second(inner) => inner.coverage(relation),
        }
    }

    fn includes_expansions(&self, relation: Relation) -> Expansions {
        match self {
            Self::First(inner) => inner.includes_expansions(relation),
            Self::Second(inner) => inner.includes_expansions(relation),
        }
    }

    fn fill_demand(&self, relation: Relation) -> FillDemand {
        match self {
            Self::First(inner) => inner.fill_demand(relation),
            Self::Second(inner) => inner.fill_demand(relation),
        }
    }
    fn node_id_demand(&self) -> TokenDemand {
        match self {
            Self::First(inner) => inner.node_id_demand(),
            Self::Second(inner) => inner.node_id_demand(),
        }
    }

    fn kind_count(&self) -> Count {
        match self {
            Self::First(inner) => inner.kind_count(),
            Self::Second(inner) => inner.kind_count(),
        }
    }

    fn named_declarations(&self) -> &'static [FileRelation] {
        match self {
            Self::First(inner) => inner.named_declarations(),
            Self::Second(inner) => inner.named_declarations(),
        }
    }

    type Reader<'a>
        = EitherReader<'a, A, B>
    where
        Self: 'a;

    fn open(&self) -> Self::Reader<'_> {
        match self {
            Self::First(inner) => EitherReader::First(inner.open()),
            Self::Second(inner) => EitherReader::Second(inner.open()),
        }
    }

    fn projections(&self) -> &'static [Relation] {
        match self {
            Self::First(inner) => inner.projections(),
            Self::Second(inner) => inner.projections(),
        }
    }

    fn recognizes(&self, path: SourcePath<'_>) -> Recognition {
        match self {
            Self::First(inner) => inner.recognizes(path),
            Self::Second(inner) => inner.recognizes(path),
        }
    }

    fn render_support(&self) -> RenderSupport {
        match self {
            Self::First(inner) => inner.render_support(),
            Self::Second(inner) => inner.render_support(),
        }
    }

    fn skips(&self) -> &'static [SkippedDirectory] {
        match self {
            Self::First(inner) => inner.skips(),
            Self::Second(inner) => inner.skips(),
        }
    }

    fn source_words(&self) -> SourceWords {
        match self {
            Self::First(inner) => inner.source_words(),
            Self::Second(inner) => inner.source_words(),
        }
    }

    fn classify_source_words(&self, texts: &[NameText<'_>], out: &mut [WordForm]) {
        match self {
            Self::First(inner) => inner.classify_source_words(texts, out),
            Self::Second(inner) => inner.classify_source_words(texts, out),
        }
    }

    fn spells(&self, kind: KindBits) -> TextCarriage {
        match self {
            Self::First(inner) => inner.spells(kind),
            Self::Second(inner) => inner.spells(kind),
        }
    }

    fn unknown_reasons(&self) -> &'static [UnknownName] {
        match self {
            Self::First(inner) => inner.unknown_reasons(),
            Self::Second(inner) => inner.unknown_reasons(),
        }
    }

    fn uses_project(&self) -> ProjectUse {
        match self {
            Self::First(inner) => inner.uses_project(),
            Self::Second(inner) => inner.uses_project(),
        }
    }

    fn vocabulary(&self) -> WalkVocabulary {
        match self {
            Self::First(inner) => inner.vocabulary(),
            Self::Second(inner) => inner.vocabulary(),
        }
    }
}

/// Static sum of two concrete [`LinkedServicePort`] implementations for
/// heterogeneous multi-language composition.
#[derive(Debug)]
enum EitherProjectService<A, B> {
    /// Previously registered language project engine(s).
    First(Arc<A>),
    /// Newly added language project engine.
    Second(Arc<B>),
}

impl<A, B> Clone for EitherProjectService<A, B> {
    fn clone(&self) -> Self {
        match self {
            Self::First(inner) => Self::First(Arc::clone(inner)),
            Self::Second(inner) => Self::Second(Arc::clone(inner)),
        }
    }
}

impl<A: LinkedServicePort, B: LinkedServicePort> LinkedServicePort for EitherProjectService<A, B> {
    fn coverage(&self, relation: Relation) -> Coverage {
        match self {
            Self::First(inner) => inner.coverage(relation),
            Self::Second(inner) => inner.coverage(relation),
        }
    }

    fn per_file_support(&self) -> PerFileSupport {
        match self {
            Self::First(inner) => inner.per_file_support(),
            Self::Second(inner) => inner.per_file_support(),
        }
    }

    fn per_file_relations(&self) -> &'static [Relation] {
        match self {
            Self::First(inner) => inner.per_file_relations(),
            Self::Second(inner) => inner.per_file_relations(),
        }
    }

    fn file_entries(
        &self,
        request: &ProjectRequest<'_>,
        file: FileId,
        bytes: &Bytes,
        entries: &mut ProjectEntries,
    ) {
        match self {
            Self::First(inner) => inner.file_entries(request, file, bytes, entries),
            Self::Second(inner) => inner.file_entries(request, file, bytes, entries),
        }
    }

    fn file_rows(
        &self,
        request: &ProjectRequest<'_>,
        file: FileId,
        bytes: &Bytes,
        observed: &ObservedEntries,
        symbols: &mut Symbols,
        rows: &mut ProjectFileRows,
    ) -> Result<Resolved, ProjectError> {
        match self {
            Self::First(inner) => inner.file_rows(request, file, bytes, observed, symbols, rows),
            Self::Second(inner) => inner.file_rows(request, file, bytes, observed, symbols, rows),
        }
    }

    fn manifest_names(&self) -> &'static [ManifestName] {
        match self {
            Self::First(inner) => inner.manifest_names(),
            Self::Second(inner) => inner.manifest_names(),
        }
    }

    fn primary_role(&self, path: SourcePath<'_>) -> PrimaryFileRole {
        match self {
            Self::First(inner) => inner.primary_role(path),
            Self::Second(inner) => inner.primary_role(path),
        }
    }

    fn project(
        &self,
        request: &ProjectRequest<'_>,
        symbols: &mut Symbols,
        out: &mut ProjectFileRows,
    ) -> Result<Resolved, ProjectError> {
        match self {
            Self::First(inner) => inner.project(request, symbols, out),
            Self::Second(inner) => inner.project(request, symbols, out),
        }
    }

    fn project_entries(&self, request: &ProjectRequest<'_>, entries: &mut ProjectEntries) {
        match self {
            Self::First(inner) => inner.project_entries(request, entries),
            Self::Second(inner) => inner.project_entries(request, entries),
        }
    }
}

/// Per-worker static reader holding `Option<W::Reader<'s>>` directly by value without heap
/// boxing or dynamic dispatch.
struct WorkerReader<'s, W: WalkEngineServicePort + 's> {
    /// Opened per-language reader reused across every file scanned by this worker.
    inner: Option<W::Reader<'s>>,
}

/// Active visit session binding a [`WorkerReader`] to its downstream consumer.
struct WorkerVisitService<'a, 's, W, C>
where
    's: 'a,
    W: WalkEngineServicePort + 's,
    W::Reader<'s>: 'a,
    C: NumberedConsumerServicePort + 'a,
{
    /// Underlying language visit session, or `None` when the claimed ordinal was out of bounds.
    inner: Option<<W::Reader<'s> as NumberedReaderServicePort>::Session<'a, C>>,
}

impl<'a, 's, W, C> From<(&'a mut WorkerReader<'s, W>, &'a mut C)>
    for WorkerVisitService<'a, 's, W, C>
where
    's: 'a,
    W: WalkEngineServicePort + 's,
    W::Reader<'s>: 'a,
    C: NumberedConsumerServicePort + 'a,
{
    fn from((reader, consumer): (&'a mut WorkerReader<'s, W>, &'a mut C)) -> Self {
        Self {
            inner: reader.inner.as_mut().map(|inner| {
                <W::Reader<'s> as NumberedReaderServicePort>::Session::<'a, C>::from((
                    inner, consumer,
                ))
            }),
        }
    }
}

impl<'a, 's, W, C> VisitServicePort for WorkerVisitService<'a, 's, W, C>
where
    's: 'a,
    W: WalkEngineServicePort + 's,
    W::Reader<'s>: 'a,
    C: NumberedConsumerServicePort + 'a,
{
    fn visit(&mut self, visit: VisitRequest<'_>, symbols: &mut Symbols) -> Result<(), WalkError> {
        let Some(session) = self.inner.as_mut() else {
            return Err(WalkError::Unsupported);
        };
        session.visit(visit, symbols)
    }
}

impl<'s, W: WalkEngineServicePort + 's> TypedReaderServicePort for WorkerReader<'s, W> {
    fn release_tree(&mut self) {
        if let Some(reader) = self.inner.as_mut() {
            reader.release_tree();
        }
    }

    type Session<'a, C>
        = WorkerVisitService<'a, 's, W, C>
    where
        Self: 'a,
        C: NumberedConsumerServicePort + 'a;
}

/// Registry opening one retained per-worker language reader per registered [`LanguageNumber`].
#[derive(Debug)]
struct WholeFileOpenersService<L> {
    /// Registered language connections indexed by [`LanguageNumber`].
    registered: Arc<L>,
}

impl<L> Clone for WholeFileOpenersService<L> {
    fn clone(&self) -> Self {
        Self {
            registered: Arc::clone(&self.registered),
        }
    }
}

impl<L> WholeFileOpenersService<L> {
    /// Builds an opener registry over the shared registered language connections in ordinal order.
    #[must_use = "pass WholeFileOpenersService into QueryWiring"]
    const fn from_shared(registered: Arc<L>) -> Self {
        Self { registered }
    }
}

impl<L: LanguagePortServicePort> WholeFileOpenersServicePort for WholeFileOpenersService<L> {
    type Instruments = L::Instruments;
    type Reader<'s>
        = WorkerReader<'s, L::Walk>
    where
        Self: 's;

    fn open(&self, number: LanguageNumber) -> Self::Reader<'_> {
        let index = usize::try_from(u32::from(number)).unwrap_or(usize::MAX);
        let connections = self.registered.connections();
        debug_assert!(
            index < connections.len(),
            "claimed language ordinal {} out of bounds for {} registered languages",
            u32::from(number),
            connections.len()
        );
        WorkerReader {
            inner: connections
                .get(index)
                .map(|connection| connection.as_ref().walk.open()),
        }
    }
}

/// Private SDK bundle service implementing [`LanguageBundleServicePort`] over a registered
/// language provider set.
struct LanguageBundleService<L>(L);

impl<Words: Clone, Trees: Clone, Syms: Clone, W, P> Clone
    for LanguageBundleService<
        RegisteredLanguages<Off, Trees, Words, Syms, LanguageConnection<W, P>>,
    >
{
    fn clone(&self) -> Self {
        Self(self.0.clone())
    }
}

impl<Words, Trees, Syms, W, P>
    RegisteredLanguages<Off, Trees, Words, Syms, LanguageConnection<W, P>>
where
    Words: InternServicePort<Instruments = Off> + 'static,
    Trees: TreesServicePort,
    Syms: SymbolTableServicePort + Clone + Send + Sync + 'static,
    W: WalkEngineServicePort + 'static,
    P: LinkedServicePort + 'static,
{
    /// Seals this registered provider set into an opaque [`LanguageBundleServicePort`] handle.
    #[must_use = "use the sealed language bundle to build linters, validators, or inspect catalog metadata"]
    pub fn into_bundle(self) -> impl LanguageBundleServicePort + 'static {
        LanguageBundleService(self)
    }
}

impl<Words, Trees, Syms, W, P> LanguageBundleServicePort
    for LanguageBundleService<
        RegisteredLanguages<Off, Trees, Words, Syms, LanguageConnection<W, P>>,
    >
where
    Words: InternServicePort<Instruments = Off> + 'static,
    Trees: TreesServicePort,
    Syms: SymbolTableServicePort + Clone + Send + Sync + 'static,
    W: WalkEngineServicePort + 'static,
    P: LinkedServicePort + 'static,
{
    fn build_linter(
        &self,
        pool: LinterPool,
        memory: MemoryBudget,
        cache: LinterCache,
    ) -> Linter<impl LintEntryServicePort + 'static + use<Words, Trees, Syms, W, P>> {
        let pool = match pool {
            LinterPool::CurrentThread => WorkerPool::current_thread(Off),
            LinterPool::Workers(workers) => WorkerPool::with_workers(workers, Off),
            LinterPool::Host => WorkerPool::default_with(Off),
            LinterPool::Unavailable(reason) => WorkerPool::unavailable(reason.0),
        };
        let cache = CacheAdapter::for_run(cache, Off);
        linter_with_memory(
            self.0.clone(),
            pool,
            MemorySelection::from(memory),
            cache.entry,
            ReportAdapter::off().entry,
        )
    }

    fn build_validator(
        &self,
    ) -> Validator<impl ValidateEntryServicePort + 'static + use<Words, Trees, Syms, W, P>> {
        Validator::new(self.0.clone())
    }

    fn skipped(&self) -> LanguageSkips {
        let linked = Languages(self.0.connections.clone());
        let vocab = ryo_language::connection::concepts::vocabulary::factory::new(Off);
        let svc = ryo_language::connection::concepts::languages::factory::new(linked, vocab, Off);
        LanguageSkips(
            svc.skipped()
                .0
                .into_iter()
                .map(|(dir, declarers)| LanguageSkip {
                    directory: FilePath::from(String::from(<&str>::from(dir))),
                    languages: declarers.into_iter().cloned().collect(),
                })
                .collect(),
        )
    }

    fn reads(&self, path: &FilePath) -> Recognition {
        let linked = Languages(self.0.connections.clone());
        let vocab = ryo_language::connection::concepts::vocabulary::factory::new(Off);
        let svc = ryo_language::connection::concepts::languages::factory::new(linked, vocab, Off);
        svc.reads(SourcePath::from(path.as_ref()))
    }

    fn languages(&self) -> LinkedLanguages {
        LinkedLanguages(
            self.0
                .connections
                .iter()
                .map(|connection| {
                    let reg = connection.as_ref();
                    LinkedLanguage {
                        name: reg.identity.name.clone(),
                        build: reg.identity.build.clone(),
                    }
                })
                .collect(),
        )
    }

    fn list_relations(&self) -> RelationSummaries {
        let catalog = build_catalog(Off);
        let mut items: Vec<RelationSummary> = catalog
            .all()
            .iter()
            .copied()
            .map(|relation| RelationSummary {
                name: RelationName::from(String::from(<&str>::from(catalog.name(relation)))),
                summary: relation_summary(relation),
            })
            .collect();
        items.sort_by(|left, right| left.name.as_ref().cmp(right.name.as_ref()));
        RelationSummaries(items)
    }

    fn describe_relation(&self, name: &RelationName) -> CatalogRelationLookup {
        let catalog = build_catalog(Off);
        let RelationLookup::Found(relation) = catalog.relation_named(NameRef::from(name.as_ref()))
        else {
            return CatalogRelationLookup::Unknown;
        };
        let description = build_description(Off);
        let terms = build_terms(Off);
        let columns = catalog
            .columns(relation)
            .iter()
            .copied()
            .map(|column| {
                let words = match description.vocabulary_of(column) {
                    Vocabulary::Closed(block) => terms
                        .words_of(block)
                        .0
                        .into_iter()
                        .map(|word| CatalogText::from(<&str>::from(word)))
                        .collect(),
                    Vocabulary::Open => Vec::new(),
                };
                ColumnDescription {
                    name: ColumnName::from(String::from(<&str>::from(catalog.column_name(column)))),
                    kind: cell_kind_label(catalog.kind(column)),
                    words,
                }
            })
            .collect();
        let languages = if description.class_of(relation) == Class::Engine {
            Vec::new()
        } else {
            self.0
                .connections
                .iter()
                .map(|connection| {
                    let reg = connection.as_ref();
                    let coverage = match reg.walk.coverage(relation) {
                        Coverage::Elsewhere => reg.project.coverage(relation),
                        walk @ (Coverage::Answers | Coverage::Absent(_)) => walk,
                    };
                    let reading = match coverage {
                        Coverage::Answers => RelationReading::Reads,
                        Coverage::Absent(cause) => RelationReading::DoesNotRead {
                            reason: CatalogText::from(<&str>::from(terms.reason_name(cause))),
                        },
                        Coverage::Elsewhere => RelationReading::DoesNotRead {
                            reason: CatalogText::from(UNAVAILABLE),
                        },
                    };
                    let unknowns = reg
                        .walk
                        .unknown_reasons()
                        .iter()
                        .map(|reason| CatalogText::from(<&str>::from(reason.text)))
                        .collect();
                    LanguageReading {
                        name: reg.identity.name.clone(),
                        reading,
                        unknowns,
                    }
                })
                .collect()
        };
        CatalogRelationLookup::Found(RelationDescription {
            name: RelationName::from(String::from(<&str>::from(catalog.name(relation)))),
            summary: relation_summary(relation),
            columns,
            languages,
        })
    }

    fn list_operators(&self) -> OperatorSummaries {
        let catalog = operator_catalog(Off);
        OperatorSummaries(
            catalog
                .operators()
                .iter()
                .copied()
                .filter_map(describe_operator_entry)
                .map(|entry| OperatorSummary {
                    name: entry.name,
                    summary: entry.summary,
                })
                .collect(),
        )
    }

    fn describe_operator(&self, name: &CatalogText) -> OperatorLookup {
        let catalog = operator_catalog(Off);
        catalog
            .operators()
            .iter()
            .copied()
            .filter_map(describe_operator_entry)
            .find(|entry| entry.name == *name)
            .map_or(OperatorLookup::Unknown, OperatorLookup::Found)
    }

    fn grammar(&self) -> GrammarProductions {
        GrammarProductions(
            GRAMMAR_PRODUCTIONS
                .iter()
                .map(|(name, form, example)| GrammarProduction {
                    name: CatalogText::from(*name),
                    form: CatalogText::from(*form),
                    example: CatalogText::from(*example),
                })
                .collect(),
        )
    }
}

/// Human-readable storage kind label for a relation column.
fn cell_kind_label(kind: CellKind) -> CatalogText {
    CELL_KIND_LABELS
        .iter()
        .find_map(|(entry, label)| (*entry == kind).then_some(CatalogText::from(*label)))
        .unwrap_or_else(|| CatalogText::from(EMPTY_LABEL))
}

/// One-sentence summary for a built-in relation.
fn relation_summary(relation: Relation) -> CatalogText {
    RELATION_SUMMARIES
        .iter()
        .find_map(|(entry, summary)| (*entry == relation).then_some(CatalogText::from(*summary)))
        .unwrap_or_else(|| CatalogText::from(EMPTY_LABEL))
}

/// Catalog description for one query operator, or `None` for internal base steps.
fn describe_operator_entry(operator: OperatorName) -> Option<OperatorDescription> {
    let spec = OPERATOR_SPECS
        .iter()
        .find(|entry| entry.operator == operator)?;
    Some(OperatorDescription {
        name: CatalogText::from(spec.name.0),
        summary: CatalogText::from(spec.summary.0),
        fields: spec
            .fields
            .iter()
            .map(|field| {
                let name = match field.label {
                    CatalogFieldLabel::Joined { head, tail } => {
                        CatalogText::from(format!("{}-{}", head.0, tail.0))
                    }
                    CatalogFieldLabel::Literal(text) => CatalogText::from(text.0),
                };
                OperatorField {
                    name,
                    requirement: field.status,
                    summary: CatalogText::from(field.detail.0),
                }
            })
            .collect(),
        notes: spec
            .notes
            .iter()
            .map(|line| CatalogText::from(line.0))
            .collect(),
        example: CatalogText::from(spec.example.0),
    })
}

/// A registration bundle with shared trees, names, and typed language connections.
type RegisteredLanguages<K, T, W, S, C> =
    LanguageRegistrations<ProviderWiring<K, WorkerFactories<T, WorkerNames<W, S>>>, C>;

/// Bind file scanning and language resources.
type QueryWiringInputs<A, B, C, D, E, F, G, H> = QueryWiring<
    QueryFiles<QueryWorkersSetup<A, B>, QuerySources<C, D>>,
    QueryPrograms<QueryLanguages<E, F>, QueryPacks<G, H>>,
>;
/// Assemble the file and program services.
fn file_inputs<A, B, C, D, E, F, G, H>(
    files: FileServices<A, B>,
    openers: C,
    population: D,
    dictionaries: E,
    language: F,
    load: G,
    snapshots: H,
) -> QueryWiringInputs<A, B, C, D, E, F, G, H> {
    QueryWiring {
        files: QueryFiles {
            workers: QueryWorkersSetup {
                visit: files.visit,
                lend: files.lend,
            },
            sources: QuerySources {
                openers,
                population,
            },
        },
        programs: QueryPrograms {
            languages: QueryLanguages {
                dictionaries,
                language,
            },
            packs: QueryPacks { load, snapshots },
        },
    }
}

/// Bind cross-file transfer and project readers.
type QueryCrossFileWiringInputs<A, B, C, D, E> =
    QueryCrossFileWiring<QueryTransfer<A, B>, QueryProjects<C, QueryReaders<D, E>>>;
/// Assemble the cross-file services.
fn project_inputs<A, B, C, D, E>(
    stores: A,
    carry: B,
    project_collect: C,
    framing: D,
    last_reader: E,
) -> QueryCrossFileWiringInputs<A, B, C, D, E> {
    QueryCrossFileWiring {
        transfer: QueryTransfer { stores, carry },
        projects: QueryProjects {
            project_collect,
            readers: QueryReaders {
                framing,
                last_reader,
            },
        },
    }
}
