//! Link or register this provider with caller-supplied dependencies.
use crate::domain::binding_facts::interface::BindingFactsServicePort;
use crate::domain::keyed_rows::interface::KeyedRowsServicePort;
use crate::domain::lexical_facts::interface::LexicalFactsServicePort;
use crate::domain::links::types::Linked;
use crate::domain::literal_facts::interface::LiteralFactsServicePort;
use crate::domain::model_declarations::interface::ModelDeclarationsServicePort;
use crate::domain::model_definitions::interface::ModelDefinitionsServicePort;
use crate::domain::model_lexical::interface::ModelLexicalServicePort;
use crate::domain::model_names::interface::{FindNameServicePort, ModelNamesServicePort};
use crate::domain::model_resolution::interface::ModelResolutionServicePort;
use crate::domain::model_view::interface::ModelViewServicePort;

use crate::domain::module_context::interface::ModuleContextServicePort as _;

use crate::domain::node::interface::NodeServicePort;

use crate::domain::relations::collections::relations as rows;

use crate::domain::language::constants::PYTHON_MANIFESTS;
use crate::domain::unresolved_names::types::Unresolved;
use crate::inbound::use_cases::project::factory as project_factory;
use crate::inbound::use_cases::walk::readers::fills::interface::{
    ReaderCatalog, Readers, RelationReadersServicePort,
};
use crate::outbound::manifest_reading::interface::ManifestReadingOutboundPort as _;
use crate::outbound::manifest_reading::types::AvailableManifests;
use crate::outbound::manifest_reading::types::{Claim, RequestedMetadata};
use crate::types::ProjectPorts;
use ryo_language::connection::concepts::manifest::types::ManifestFile;
use ryo_language::project::concepts::provider::interface::PerFileServicePort as PerFileProject;

use crate::domain::model_view::types::PythonFile;
use crate::outbound::manifest_reading::adapters::{pep621, pip, pipenv, poetry, uv};
use crate::outbound::manifest_reading::interface::RequirementPorts;
use crate::outbound::module_context::adapters::filesystem;
use crate::settings::Settings;
use crate::types::{ExpressionReaders, ReaderViews, SemanticRows};
use crate::types::{ModelLookups, ScalarReaders};
use rows::annotation_evaluation;
use ryo_language::connection::concepts::fill_binding::interface::FillBindingServicePort;
use ryo_language::connection::concepts::keyed_fill_binding::interface::KeyedFillBindingServicePort;
use ryo_language::{ConstantKey, ExpressionShape, ExpressionType};
use ryo_language::{FunctionTerminal, NumericLiteral, StandardLibraryImport};

use ryo_language::TermsServicePort;
use ryo_language::UnknownReason;
use ryo_language::author::concepts::symbol_table::interface::SymbolTableServicePort as _;
use ryo_language::walk::interface::WalkServicePort;

use ryo_language::CatalogServicePort;
use ryo_language::CellsServicePort as CellsPort;
use ryo_language::DescriptionServicePort;
use ryo_language::Instruments;
use ryo_language::InternServicePort as Dictionaries;
use ryo_language::TreeLookupServicePort as TreeLookup;
use ryo_language::author::concepts::diagnostics::interface::DiagnosticsServicePort as DiagnosticRows;
use ryo_language::author::concepts::files::interface::FilesServicePort;
use ryo_language::author::concepts::project_context::interface::ProjectContextServicePort;
use ryo_language::author::concepts::token_words::interface::TokenWordsServicePort as _;
use ryo_language::author::errors::FixedNamesError;
use ryo_language::author::types::ProjectDependencies;
use ryo_language::connection::types::LanguageConnection;
use ryo_language::project::concepts::linked::interface::LinkedServicePort;
use ryo_language::project::concepts::provider::interface::ProviderServicePort;
use ryo_language::project::interface::ProjectServicePort;
use ryo_language::project::types::{ReaderRoles, TextRoles};
use ryo_language::walk::concepts::bound_walk::interface::BoundWalkServicePort as _;
use ryo_language::walk::concepts::numbered::interface::NumberedServicePort;
use ryo_language::walk::concepts::policy::interface::PolicyServicePort;
use ryo_language::walk::concepts::registrar::interface::RegistrarServicePort;
use ryo_language::walk::concepts::syntax_tree_provider::interface::SyntaxTreeProviderServicePort;
use ryo_language::walk::concepts::walk_factory::interface::WalkFactoryServicePort;
use ryo_language::walk::concepts::walk_provider::interface::WalkProviderServicePort;
use std::sync::Arc;

/// Bind the selected inputs once and construct a walk for each reader.
pub(crate) fn build_walk<I, D, Words, Lookup, Cells, Terms, Selector, Diagnostics>(
    instruments: I,
    dependencies: D,
) -> impl WalkFactoryServicePort<
    Worker: WalkProviderServicePort<Instruments = I>
                + SyntaxTreeProviderServicePort
                + PolicyServicePort,
>
where
    I: Instruments,
    D: Fn(
            I,
        )
            -> TextRoles<Words, Lookup, Cells, ReaderRoles<Terms, Selector>, Diagnostics, Settings>
        + Send
        + Sync
        + 'static,
    Words: Dictionaries<Instruments = I>,
    Lookup: TreeLookup,
    Cells: CellsPort + Clone + Send + Sync + 'static,
    Selector: WalkServicePort + Send + Sync + 'static,
    Terms: TermsServicePort + Clone + Send + Sync + 'static,
    Diagnostics: DiagnosticRows + Send + Sync + 'static,
{
    let selected = ryo_language::walk::concepts::bound_walk::factory::new(
        instruments.clone(),
        dependencies,
        (
            crate::domain::buffers::factory::new,
            crate::outbound::syntax::adapters::ruff_python_parser::factory::new,
            crate::domain::language::factory::new,
            crate::domain::syntax::factory::new,
            crate::inbound::use_cases::walk::readers::fills::factory::new,
            crate::outbound::notes::adapters::postcard::factory::new,
            crate::outbound::brace_format::adapters::ruff_literal_braceformat::factory::new,
            crate::outbound::format_syntax::adapters::ruff_literal_cformat::factory::new,
            crate::outbound::literal_expression::adapters::ruff_string_annotation::factory::new,
            crate::domain::node::factory::new,
            crate::domain::labels::factory::new,
            crate::domain::model_declarations::factory::new,
            crate::domain::model_definitions::factory::new,
            crate::domain::model_resolution::factory::new,
            crate::domain::model_lexical::factory::new,
            crate::domain::model_frames::factory::new,
            crate::domain::model_schedule::factory::new,
            crate::domain::model_reaching::factory::new,
            crate::domain::model_flow::factory::new,
            crate::domain::model_view::factory::new,
            crate::domain::model_names::factory::new,
            crate::domain::unresolved_names::factory::new,
            crate::domain::qualification::factory::new,
            crate::domain::lexical_facts::factory::new,
            crate::domain::literal_facts::factory::new,
            crate::domain::rendering::factory::new,
            crate::domain::spec_facts::factory::new,
            crate::domain::token_links::factory::new,
            crate::domain::layout_facts::factory::new,
            crate::domain::indent_region::factory::new,
            crate::domain::format_syntax::factory::new,
            crate::domain::raw_format::factory::new,
            crate::domain::literal_expression_parsing::factory::new,
            crate::domain::standard_format_spec::factory::new,
            crate::domain::expression_fields::factory::new,
            crate::domain::node_fields::factory::new,
            crate::domain::string_annotations::factory::new,
            crate::domain::semantic_syntax::factory::new,
            crate::domain::fact_notes::factory::new,
            crate::domain::brace_grammar::factory::new,
            crate::domain::percent_grammar::factory::new,
            build_readers,
            crate::outbound::syntax_tree::adapters::ruff_tree::factory::new,
        ),
    );
    move || crate::inbound::use_cases::walk::factory::new(instruments.clone(), selected.parts())
}

/// Share the same lexical and binding choices between whole-file and keyed reads.
pub(crate) fn semantic_rows<Decl, Defs, Resolve, M, I, G, L, N, S, Voc>(
    view: Arc<M>,
    spelling: Voc,
    nodes: G,
    lexical: Arc<L>,
    names: N,
    model: &ModelLookups<I, S, Voc, Decl, Defs, Resolve>,
) -> SemanticRows<
    Arc<
        impl BindingFactsServicePort
        + Send
        + Sync
        + 'static
        + use<Decl, Defs, Resolve, M, Voc, I, G, L, N, S>,
    >,
    Arc<
        impl KeyedRowsServicePort
        + Send
        + Sync
        + 'static
        + use<Decl, Defs, Resolve, M, Voc, I, G, L, N, S>,
    >,
>
where
    M: ModelViewServicePort + Send + Sync + 'static,
    Voc: ModelNamesServicePort,
    Decl: ModelDeclarationsServicePort + Clone + Send + Sync + 'static,
    Defs: ModelDefinitionsServicePort + Clone + Send + Sync + 'static,
    Resolve: ModelResolutionServicePort + Clone + Send + Sync + 'static,
    I: Instruments,
    S: ModelLexicalServicePort + Clone + Send + Sync + 'static,
    G: NodeServicePort + Clone + Send + Sync + 'static,
    L: LexicalFactsServicePort + Send + Sync + 'static,
    N: FindNameServicePort + Clone + Send + Sync + 'static,
{
    let instruments = model.instruments.clone();
    let lookup = Arc::new(crate::domain::lookup_path::factory::new(
        spelling.clone(),
        model.lexical.clone(),
        Arc::clone(&lexical),
        model.declarations.clone(),
        model.definitions.clone(),
        instruments.clone(),
    ));
    let bindings = Arc::new(crate::domain::binding_facts::factory::new(
        Arc::clone(&view),
        spelling,
        model.lexical.clone(),
        Arc::clone(&lexical),
        Arc::clone(&lookup),
        instruments.clone(),
    ));
    let keyed = Arc::new(crate::domain::keyed_rows::factory::new(
        nodes,
        lexical,
        Arc::clone(&bindings),
        lookup,
        names,
        view,
        instruments,
    ));
    SemanticRows { bindings, keyed }
}

/// Bind key and shape readers to the same key vocabulary.
fn expression_readers<I, G, V, Q, T>(
    kit: I,
    nodes: G,
    spelling: V,
    lookup: Q,
    literals: T,
) -> ExpressionReaders<
    impl for<'a> KeyedFillBindingServicePort<
        Instruments = I,
        Relation = ConstantKey,
        File<'a> = PythonFile<'a>,
    > + Send
    + Sync
    + 'static,
    impl for<'a> KeyedFillBindingServicePort<
        Instruments = I,
        Relation = ExpressionShape,
        File<'a> = PythonFile<'a>,
    > + Send
    + Sync
    + 'static,
    impl for<'a> KeyedFillBindingServicePort<
        Instruments = I,
        Relation = ExpressionType,
        File<'a> = PythonFile<'a>,
    > + Send
    + Sync
    + 'static,
>
where
    I: Instruments,
    G: NodeServicePort + Clone + Send + Sync + 'static,
    V: ModelNamesServicePort,
    Q: TreeLookup,
    T: LiteralFactsServicePort + Clone + Send + Sync + 'static,
{
    let kit_copy = || kit.clone();
    let words = || spelling.clone();
    let facts = crate::domain::type_facts::factory::new(nodes.clone(), literals, kit_copy());
    let shapes = crate::domain::expression_shapes::factory::new(nodes.clone(), kit_copy());
    let types = crate::domain::expression_types::factory::new(words(), nodes.clone(), kit_copy());
    let numbers = crate::domain::constant_numbers::factory::new(kit_copy());
    let index = ryo_language::author::concepts::keys::factory::new(kit_copy());
    let table_policy = crate::domain::model::factory::new(kit_copy());
    let keys = crate::domain::key_facts::factory::new(
        words(),
        nodes.clone(),
        numbers,
        index.clone(),
        table_policy.clone(),
        kit_copy(),
    );
    let shape_facts = crate::domain::shape_facts::factory::new(
        lookup,
        spelling,
        nodes.clone(),
        index,
        table_policy,
        kit_copy(),
    );
    ExpressionReaders {
        constant_key: rows::constant_key::factory::new(kit_copy(), nodes, keys),
        expression_shape: rows::expression_shape::factory::new(shape_facts, kit_copy(), shapes),
        expression_type: rows::expression_type::factory::new(kit, types, facts),
    }
}

/// Bind the Python grammar and release policies used by scalar readers.
fn scalar_readers<I, V, G>(
    kit: I,
    spelling: V,
    nodes: G,
) -> ScalarReaders<
    impl for<'a> FillBindingServicePort<
        Instruments = I,
        Relation = FunctionTerminal,
        File<'a> = PythonFile<'a>,
    > + Send
    + Sync
    + 'static,
    impl for<'a> FillBindingServicePort<
        Instruments = I,
        Relation = NumericLiteral,
        File<'a> = PythonFile<'a>,
    > + Send
    + Sync
    + 'static,
    impl for<'a> FillBindingServicePort<
        Instruments = I,
        Relation = StandardLibraryImport,
        File<'a> = PythonFile<'a>,
    > + Send
    + Sync
    + 'static,
>
where
    I: Instruments,
    V: ModelNamesServicePort,
    G: NodeServicePort + Clone + Send + Sync + 'static,
{
    let record = || kit.clone();
    let words = || spelling.clone();
    let node = || nodes.clone();
    let arguments = crate::domain::name_facts::factory::new(words(), node(), record());
    ScalarReaders {
        function_terminal: rows::function_terminal::factory::new(
            crate::domain::terminal_facts::factory::new(
                words(),
                node(),
                crate::domain::terminal_flow::factory::new(record()),
                record(),
            ),
            record(),
        ),
        numeric_literal: rows::numeric_literal::factory::new(
            record(),
            crate::domain::numeric_literals::factory::new(
                words(),
                node(),
                ryo_language::author::concepts::decoded::factory::new(record()),
                record(),
            ),
        ),
        standard_library_import: rows::standard_library_import::factory::new(
            record(),
            crate::domain::standard_library::factory::new(spelling, nodes, kit, arguments),
        ),
    }
}

/// Bind every catalog reader once to the worker's instruments and projections.
pub(crate) fn build_readers<Decl, Defs, Resolve, M, Q, I, L, S, Voc, Diag, G, Lit, Selector>(
    ReaderViews {
        view,
        nodes,
        lexical,
    }: ReaderViews<Arc<M>, G, Arc<L>>,
    lookup: Q,
    spelling: Voc,
    diagnostics: Diag,
    model: &ModelLookups<I, S, Voc, Decl, Defs, Resolve>,
    literals: Lit,
    selector: Selector,
) -> impl RelationReadersServicePort<I>
+ use<Decl, Defs, Resolve, M, Q, Diag, Voc, I, L, S, G, Lit, Selector>
where
    Selector: WalkServicePort + Send + Sync + 'static,
    Lit: LiteralFactsServicePort + Clone + Send + Sync + 'static,
    M: ModelViewServicePort + Send + Sync + 'static,
    G: NodeServicePort + Clone + Send + Sync + 'static,
    Diag: DiagnosticRows + Send + Sync + 'static,
    Voc: ModelNamesServicePort,
    Decl: ModelDeclarationsServicePort + Clone + Send + Sync + 'static,
    Defs: ModelDefinitionsServicePort + Clone + Send + Sync + 'static,
    Resolve: ModelResolutionServicePort + Clone + Send + Sync + 'static,
    I: Instruments,
    S: ModelLexicalServicePort + Clone + Send + Sync + 'static,
    L: LexicalFactsServicePort + Send + Sync + 'static,
    Q: TreeLookup,
{
    let kit = model.instruments.clone();
    let words = || spelling.clone();
    let record = || kit.clone();
    let view_copy = || Arc::clone(&view);
    let node = || nodes.clone();
    let text = || literals.clone();
    let scalars = scalar_readers(record(), words(), node());
    let expressions = expression_readers(record(), node(), words(), lookup.clone(), text());
    let shared = Arc::clone(&lexical);
    let pool = model.names.clone();
    let SemanticRows { bindings, keyed } =
        semantic_rows(view_copy(), words(), node(), shared, pool, model);
    let links = crate::domain::token_links::factory::new(record());
    let layout = || crate::domain::layout_facts::factory::new(node(), links.clone(), record());
    let children = || crate::domain::node_categories::factory::new(record());
    let arguments = || crate::domain::name_facts::factory::new(words(), node(), record());
    let evaluation = crate::domain::annotation_evaluation::factory::new(node(), record());
    let syntax = crate::domain::semantic_syntax::factory::new(words(), node(), record());
    let binding = || Arc::clone(&bindings);
    let key = || Arc::clone(&keyed);
    let names = || Arc::clone(&lexical);
    let features = rows::compiler_feature::factory::new(lookup.clone(), words(), record());
    let annotations =
        annotation_evaluation::factory::new(node(), lookup, words(), record(), evaluation);
    let last_arguments = arguments();
    let catalog = ReaderCatalog {
        binding_event: rows::binding_event::factory::new(record(), binding()),
        binding_resolution: rows::binding_resolution::factory::new(record(), binding()),
        binding_use: rows::binding_use::factory::new(record(), binding()),
        annotation_evaluation: annotations,
        compiler_feature: features,
        defines: rows::defines::factory::new(record(), names()),
        embedded_expression: rows::embedded_expression::factory::new(record(), syntax),
        function_terminal: scalars.function_terminal,
        implicit_symbol: rows::implicit_symbol::factory::new(record(), names()),
        language_target: rows::language_target::factory::new(record()),
        qualified_name: rows::qualified_name::factory::new(record(), names()),
        source_location: rows::source_location::factory::new(record(), node(), layout()),
        syntax_error: rows::syntax_error::factory::new(record(), diagnostics),
        binding_read: rows::binding_read::factory::new(record(), binding(), key()),
        binding_shadow: rows::binding_shadow::factory::new(record(), binding(), key()),
        constant_key: expressions.constant_key,
        expression_shape: expressions.expression_shape,
        expression_type: expressions.expression_type,
        function: rows::function::factory::new(words(), record(), node()),
        inherits: rows::inherits::factory::new(
            arguments(),
            model.lexical.clone(),
            words(),
            record(),
            node(),
        ),
        lookup_scope: rows::lookup_scope::factory::new(record(), bindings, key()),
        reference: rows::reference::factory::new(record(), names(), key()),
        resolves: rows::resolves::factory::new(record(), names(), key()),
        scope: rows::scope::factory::new(record(), lexical, keyed),
        token_link: rows::token_link::factory::new(
            words(),
            record(),
            node(),
            links.clone(),
            layout(),
        ),
        annotates: rows::annotates::factory::new(words(), record(), node(), children()),
        assigns: rows::assigns::factory::new(view_copy(), record(), node(), text(), children()),
        static_call: rows::static_call::factory::new(
            arguments(),
            view_copy(),
            words(),
            record(),
            node(),
            children(),
        ),
        bytes_literal: rows::bytes_literal::factory::new(view_copy(), record(), text()),
        call_argument: rows::call_argument::factory::new(record(), arguments()),
        comment: rows::comment::factory::new(words(), record(), node(), layout()),
        decorates: rows::decorates::factory::new(words(), record(), node(), arguments()),
        identifier: rows::identifier::factory::new(record(), node(), words()),
        interpolated_string_literal: rows::interpolated_string_literal::factory::new(
            record(),
            text(),
        ),
        literal_properties: rows::literal_properties::factory::new(record(), text()),
        numeric_literal: scalars.numeric_literal,
        parameter: rows::parameter::factory::new(words(), record(), node(), arguments()),
        standard_library_import: scalars.standard_library_import,
        static_import: rows::static_import::factory::new(
            view_copy(),
            spelling,
            record(),
            nodes,
            last_arguments,
        ),
        string_literal: rows::string_literal::factory::new(view, kit, literals),
    };
    Readers {
        assemble: move || catalog,
        selector,
    }
}

/// Compose the Python project reader and its manifest adapters.
pub(crate) fn build_project<I, F, C, Registry>(
    instruments: I,
    dependencies: ProjectDependencies<F, C>,
    registrar: &Registry,
) -> impl ProviderServicePort<Derived = Linked> + PerFileProject + 'static + use<I, F, C, Registry>
where
    Registry: RegistrarServicePort,
    I: Instruments,
    F: FilesServicePort + Send + Sync + 'static,
    C: ProjectContextServicePort + Send + Sync + 'static,
{
    let table = registrar.symbol_table().manifest_symbols();
    let unnamed = table.unknown_symbol(UnknownReason::from(Unresolved::UnnamedRequirement));
    let symbols =
        ryo_language::connection::concepts::manifest::factory::new(instruments.clone(), table);
    let patterns = crate::domain::patterns::factory::new(instruments.clone());
    let packages = crate::domain::packages::factory::new(patterns, instruments.clone());
    let requirements =
        crate::domain::dependencies::factory::new(packages.clone(), unnamed, instruments.clone());
    let reader_ports = RequirementPorts {
        packages: packages.clone(),
        dependencies: requirements.clone(),
    };
    let context = crate::domain::module_context::factory::new(instruments.clone());
    let inventory = context.inventory();
    let pip_instruments = instruments.clone();
    let pep = pep621::factory::new(reader_ports.clone(), instruments.clone());
    let workspace = uv::factory::new(packages.clone(), instruments.clone());
    let poetry = poetry::factory::new(reader_ports.clone(), instruments.clone());
    let pipenv = pipenv::factory::new(reader_ports.clone(), instruments.clone());
    project_factory::new(
        instruments.clone(),
        symbols,
        move |available: &[ManifestFile], batch| {
            let pip = pip::factory::new(
                reader_ports.clone(),
                pip_instruments.clone(),
                AvailableManifests(available.to_vec()),
            );
            for file in available {
                let RequestedMetadata(Some(demand)) = RequestedMetadata::from((&*batch, file))
                else {
                    continue;
                };
                if pep.claims(&file.path) == Claim::Reads {
                    batch.extend([(file, pep.read(file, demand))]);
                }
                if workspace.claims(&file.path) == Claim::Reads {
                    batch.extend([(file, workspace.read(file, demand))]);
                }
                if poetry.claims(&file.path) == Claim::Reads {
                    batch.extend([(file, poetry.read(file, demand))]);
                }
                if pip.claims(&file.path) == Claim::Reads {
                    batch.extend([(file, pip.read(file, demand))]);
                }
                if pipenv.claims(&file.path) == Claim::Reads {
                    batch.extend([(file, pipenv.read(file, demand))]);
                }
            }
        },
        ProjectPorts {
            packages: packages.clone(),
            dependencies: requirements,
            manifests: crate::domain::manifests::factory::new(instruments.clone()),
            links: crate::domain::links::factory::new(instruments.clone()),
            namespace: crate::domain::project_namespace::factory::new(instruments.clone()),
            merging: crate::domain::merging::factory::new(instruments.clone()),
            files: dependencies.files,
            project_context: dependencies.context,
            manifest_names: PYTHON_MANIFESTS,

            module_context: filesystem::factory::new(context, inventory, instruments.clone()),
            notes: crate::outbound::notes::adapters::postcard::factory::new(instruments),
        },
    )
}

/// Registers Python's concrete walk and project reader with `registrar`.
///
/// # Errors
///
/// Returns `FixedNamesError` if Python's fixed vocabulary contains an empty or duplicate entry.
pub fn new<
    I,
    ProjectSelection,
    WorkerPolicy,
    F,
    C,
    R,
    D,
    Words,
    Lookup,
    Cells,
    Diagnostics,
    Terms,
    Selector,
    RegistrationWords,
    Encoder,
    Catalog,
    Description,
>(
    dependencies: D,
    dictionaries: RegistrationWords,
    cells: Encoder,
    catalog: Catalog,
    description: Description,
    registrar: &R,
) -> Result<
    LanguageConnection<
        impl NumberedServicePort<Worker: SyntaxTreeProviderServicePort + PolicyServicePort>
        + 'static
        + use<
            I,
            ProjectSelection,
            WorkerPolicy,
            F,
            C,
            R,
            D,
            Words,
            Lookup,
            Cells,
            Diagnostics,
            Terms,
            Selector,
            RegistrationWords,
            Encoder,
            Catalog,
            Description,
        >,
        impl LinkedServicePort
        + 'static
        + use<
            I,
            ProjectSelection,
            WorkerPolicy,
            F,
            C,
            R,
            D,
            Words,
            Lookup,
            Cells,
            Diagnostics,
            Terms,
            Selector,
            RegistrationWords,
            Encoder,
            Catalog,
            Description,
        >,
    >,
    FixedNamesError,
>
where
    Description: DescriptionServicePort + Send + Sync + 'static,
    Catalog: CatalogServicePort + Send + Sync + 'static,
    Encoder: CellsPort + Send + Sync + 'static,
    RegistrationWords: Dictionaries<Instruments = I>,
    I: Instruments,
    F: FilesServicePort + Send + Sync + 'static,
    C: ProjectContextServicePort + Send + Sync + 'static,
    D: ProjectServicePort<
            I,
            ProjectSelection,
            WorkerPolicy,
            Project = ProjectSelection,
            Worker = WorkerPolicy,
        >,
    D::Project: Fn() -> ProjectDependencies<F, C>,
    D::Worker: Fn(
            I,
        )
            -> TextRoles<Words, Lookup, Cells, ReaderRoles<Terms, Selector>, Diagnostics, Settings>
        + Send
        + Sync
        + 'static,
    Words: Dictionaries<Instruments = I>,
    Lookup: TreeLookup,
    Cells: CellsPort + Clone + Send + Sync + 'static,
    Selector: WalkServicePort + Send + Sync + 'static,
    Terms: TermsServicePort + Clone + Send + Sync + 'static,
    Diagnostics: DiagnosticRows + Send + Sync + 'static,
    R: RegistrarServicePort,
{
    let project_inputs = dependencies.project();
    let selection = ProjectServicePort::into_worker(dependencies);
    let instruments = selection.instruments;
    let walk = build_walk(instruments.clone(), selection.worker);
    let project = build_project(instruments.clone(), project_inputs, registrar);
    ryo_language::link!(
        crate::domain::language::constants::NAME,
        walk: walk,
        project: project,
        manifests: crate::types::PythonManifests,

        dictionaries: dictionaries,
        cells: cells,
        catalog: catalog,
        description: description,
        instruments: instruments,
        register: registrar,
    )
}
