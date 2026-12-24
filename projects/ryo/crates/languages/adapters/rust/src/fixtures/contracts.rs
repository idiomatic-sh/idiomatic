//! Test instances of the production language contracts.
use crate::domain::attribute_paths::interface::AttributePathsServicePort;
use crate::domain::bindings::interface::BindingsServicePort;
use crate::domain::declarations::interface::DeclarationsServicePort;
use crate::domain::declarations::types::DeclarationReaders;
use crate::domain::file_view::interface::FileViewServicePort;
use crate::domain::implementations::interface::ImplementationsServicePort;
use crate::domain::imports::interface::ImportsServicePort;
use crate::domain::imports::types::ImportSpelling;
use crate::domain::links::types::Linked;
use crate::domain::navigation::interface::NavigationServicePort;
use crate::domain::references::interface::ReferencesServicePort;
use crate::domain::resolutions::interface::ResolutionsServicePort;
use crate::domain::rust_columns::interface::RustColumnsServicePort as Columns;
use crate::domain::scopes::interface::ScopesServicePort;
use crate::domain::string_literals::interface::StringLiteralsServicePort;
use crate::domain::syntax::types::{OpaqueMacros, ParserScratch};
use crate::domain::visibilities::interface::VisibilitiesServicePort;
use crate::fixtures::contract::QuietKit;
use crate::lib_test::wiring;
use crate::outbound::syntax::interface::SyntaxOutboundPort as RustSyntaxOutboundPort;
use ryo_language::CellsServicePort as Cells;
use ryo_language::Instruments;
use ryo_language::InternServicePort as Dictionaries;
use ryo_language::TreeLookupServicePort as TreeLookup;
use ryo_language::TreesServicePort as FileTrees;
use ryo_language::author::concepts::decoded::interface::DecodedServicePort as Decoded;
use ryo_language::author::errors::FixedNamesError;
use ryo_language::author::types::ProjectDependencies;
use ryo_language::connection::concepts::source_words::types::SourceWords;
use ryo_language::connection::types::LanguageConnection;
use ryo_language::project::concepts::linked::interface::LinkedServicePort;
use ryo_language::project::concepts::provider::interface::ProviderServicePort as ProjectUseCase;
use ryo_language::project::concepts::provider::types::NoPerFileReader as NoPerFileProject;
use ryo_language::project::types::ExpansionRoles;
use ryo_language::project::types::TextRoles;
use ryo_language::walk::concepts::bound_walk::types::WalkParts;
use ryo_language::walk::concepts::language::interface::LanguageServicePort;
use ryo_language::walk::concepts::numbered::interface::NumberedServicePort;
use ryo_language::walk::concepts::policy::interface::PolicyServicePort;
use ryo_language::walk::concepts::syntax_read::interface::SyntaxReadServicePort as SyntaxOutboundPort;
use ryo_language::walk::concepts::syntax_tree_provider::interface::SyntaxTreeProviderServicePort;
use ryo_language::walk::concepts::walk_factory::interface::WalkFactoryServicePort;
use ryo_language::walk::concepts::walk_provider::interface::WalkProviderServicePort;

/// Use the production factory with quiet instruments for policy and reader checks.
pub(crate) fn linked()
-> Result<LanguageConnection<impl NumberedServicePort, impl LinkedServicePort>, FixedNamesError> {
    let kit = QuietKit;
    let dependencies = move || ProjectDependencies {
        files: ryo_language::author::concepts::files::factory::new(kit),
        context: ryo_language::author::concepts::project_context::factory::new(kit),
    };
    let dictionaries = ryo_provider_fixtures::dictionaries(kit);
    let trees = ryo_provider_fixtures::trees(QuietKit);
    let words = dictionaries.clone();
    let lookup = FileTrees::lookup(&trees).clone();
    let selected = ryo_language::factory::new(QuietKit, dependencies, move |observer: QuietKit| {
        TextRoles {
            dictionaries: words.clone(),
            lookup: lookup.clone(),
            cells: ryo_provider_fixtures::cells(observer),
            source: (),
            diagnostics: (),
            relations: wiring::roles(
                observer,
                ryo_language::author::concepts::keys::factory::new(observer),
            ),
        }
    });
    crate::factory::new(
        selected,
        dictionaries,
        ryo_provider_fixtures::cells(kit),
        ryo_provider_fixtures::catalog(kit),
        ryo_provider_fixtures::description(kit),
        &ryo_language::walk::concepts::registrar::factory::new(
            ryo_language::author::concepts::token_words::factory::new(wiring::table(kit), kit),
            trees,
            kit,
        ),
    )
}

/// The `walk` use case over the language's real syntax and notes adapters.
#[must_use = "builds the concrete Rust walk for crate unit tests"]
pub(crate) fn walk()
-> impl WalkProviderServicePort<Instruments = QuietKit> + SyntaxTreeProviderServicePort + PolicyServicePort
{
    walk_with(QuietKit)
}

/// The production walk with a kit supplied by the unit test.
#[must_use = "builds the Rust walk with the caller's instruments"]
pub(crate) fn walk_with<I>(
    instruments: I,
) -> impl WalkProviderServicePort<Instruments = I> + SyntaxTreeProviderServicePort + PolicyServicePort
where
    I: Instruments,
{
    worker(instruments.clone(), instruments)
}

/// The `project` use case over the language's real outbound adapters.
#[must_use = "builds the concrete Rust project reader for crate unit tests"]
pub(crate) fn project() -> impl ProjectUseCase<Derived = Linked, PerFile = NoPerFileProject> {
    crate::factory::build_project(
        QuietKit,
        ProjectDependencies {
            files: ryo_language::author::concepts::files::factory::new(QuietKit),
            context: ryo_language::author::concepts::project_context::factory::new(QuietKit),
        },
    )
}

/// Select a real worker with a separate kit for tree storage.
pub(crate) fn worker<I>(
    kit: I,
    storage: I,
) -> impl WalkProviderServicePort<Instruments = I> + SyntaxTreeProviderServicePort + PolicyServicePort
where
    I: Instruments,
{
    let words = ryo_provider_fixtures::dictionaries(kit.clone());
    let lookup = FileTrees::lookup(&ryo_provider_fixtures::trees(storage)).clone();
    let selected = move |observer: I| TextRoles {
        dictionaries: words.clone(),
        lookup: lookup.clone(),
        cells: ryo_provider_fixtures::cells(observer.clone()),
        source: (),
        diagnostics: (),
        relations: wiring::roles(
            observer.clone(),
            ryo_language::author::concepts::keys::factory::new(observer),
        ),
    };
    WalkFactoryServicePort::worker(&crate::factory::build_walk(kit, selected))
}

/// Select preorder traversal for a Rust worker.
pub(crate) fn file_view<I>(
    instruments: I,
    dictionaries: impl Dictionaries<Instruments = I>,
    elements: impl Columns + Clone + Send + Sync,
) -> impl FileViewServicePort + Clone + Send + Sync
where
    I: Instruments,
{
    crate::domain::file_view::factory::new(
        instruments.clone(),
        dictionaries,
        elements,
        crate::domain::spelling::factory::new(instruments),
    )
}

/// The syntax adapter, its screening declarations and the decoder shared with numeric readers.
pub(crate) struct RustSyntaxInputs<S, D> {
    /// Parser bound to the worker.
    pub(crate) syntax: S,
    /// Decode the properties written by this parser.
    pub(crate) decoded: D,
}

/// Syntax lookup and language vocabulary selected for one Rust worker.
pub(crate) struct RustLanguageInputs<Q, L> {
    /// Interpret the columns yielded by the registered tree worker.
    pub(crate) lookup: Q,
    /// Resolve the vocabulary supplied by the language registration.
    pub(crate) language: L,
}
/// Builds the concrete Rust walk wired with its parser, notes codec, and measuring kit.
pub(crate) fn build_worker<I>(
    instruments: I,
    language_inputs: RustLanguageInputs<
        impl TreeLookup,
        impl LanguageServicePort + Send + Sync + 'static,
    >,
    view: impl FileViewServicePort + Clone + Send + Sync + 'static,
    elements: impl Columns + Clone + Send + Sync + 'static,
    cells: impl Cells + Clone + Send + Sync + 'static,
    scopes: impl ScopesServicePort + Clone + Send + Sync + 'static,
    decoded: impl Decoded + Clone + Send + Sync + 'static,
) -> impl WalkProviderServicePort<Instruments = I> + SyntaxTreeProviderServicePort + PolicyServicePort
where
    I: Instruments,
{
    let syntax = crate::outbound::syntax::adapters::ra_ap_syntax::factory::new(
        OpaqueMacros(&crate::domain::syntax::constants::OPAQUE_MACROS),
        instruments.clone(),
        decoded.clone(),
    );
    worker_with_syntax(
        instruments,
        language_inputs,
        view,
        elements,
        cells,
        scopes,
        RustSyntaxInputs { syntax, decoded },
    )
}

/// Bind the selected syntax adapter to the same worker graph as the catalog readers.
pub(crate) fn worker_with_syntax<I>(
    instruments: I,
    RustLanguageInputs { lookup, language }: RustLanguageInputs<
        impl TreeLookup,
        impl LanguageServicePort + Send + Sync + 'static,
    >,
    view: impl FileViewServicePort + Clone + Send + Sync + 'static,
    elements: impl Columns + Clone + Send + Sync + 'static,
    cells: impl Cells + Clone + Send + Sync + 'static,
    scopes: impl ScopesServicePort + Clone + Send + Sync + 'static,
    RustSyntaxInputs { syntax, decoded }: RustSyntaxInputs<
        impl SyntaxOutboundPort<I, Scratch = ParserScratch>
        + AsRef<SourceWords>
        + RustSyntaxOutboundPort,
        impl Decoded + Clone + Send + Sync + 'static,
    >,
) -> impl WalkProviderServicePort<Instruments = I> + SyntaxTreeProviderServicePort + PolicyServicePort
where
    I: Instruments,
{
    let roles = wiring::roles(
        instruments.clone(),
        ryo_language::author::concepts::keys::factory::new(instruments.clone()),
    );
    crate::inbound::use_cases::walk::factory::new(
        instruments,
        WalkParts {
            roles: TextRoles {
                dictionaries: (),
                lookup,
                cells,
                source: (),
                diagnostics: (),
                relations: ExpansionRoles {
                    elements: roles.elements,
                    decoded,
                    names: roles.names,
                    symbols: roles.symbols,
                    builders: roles.builders,
                    shapes: roles.shapes,
                    index: roles.index,
                    expansion_marks: roles.expansion_marks,
                },
            },
            constructors: (
                move |_, _, _| syntax,
                move |_| language,
                crate::domain::syntax::factory::new,
                crate::inbound::use_cases::walk::readers::fills::factory::new,
                crate::outbound::notes::adapters::postcard::factory::new,
                move |_, (), _, _| view,
                crate::domain::fields::factory::new,
                crate::domain::labels::factory::new,
                crate::domain::model::factory::new,
                crate::domain::navigation::factory::new,
                move |_, _, _, _, _| scopes,
                crate::domain::mention::factory::new,
                crate::domain::refinements::factory::new,
                crate::domain::fact_extraction::factory::new,
                crate::factory::build_readers,
                crate::domain::buffers::factory::new,
                move |_, _, _| elements,
                crate::domain::spelling::factory::new,
                crate::outbound::syntax_tree::adapters::ra_tree::factory::new,
            ),
        },
    )
}

/// The same mixed-child reads as the worker.
pub(crate) fn columns(kit: impl Instruments) -> impl Columns + Clone + Send + Sync + 'static {
    crate::domain::rust_columns::factory::new(
        kit.clone(),
        FileTrees::lookup(&ryo_provider_fixtures::trees(kit)).clone(),
        crate::outbound::syntax::adapters::ra_ap_syntax::fixtures::decoder(),
    )
}
/// Select lexical scope from a worker's own tree reads.
pub(crate) fn scopes(kit: impl Instruments) -> impl ScopesServicePort + Clone + Send + Sync {
    let view = file_view(
        kit.clone(),
        ryo_provider_fixtures::dictionaries(kit.clone()),
        columns(kit.clone()),
    );
    crate::domain::scopes::factory::new(
        kit.clone(),
        view,
        columns(kit.clone()),
        ryo_provider_fixtures::cells(kit.clone()),
        crate::domain::navigation::factory::new(
            kit.clone(),
            columns(kit.clone()),
            crate::domain::spelling::factory::new(kit),
        ),
    )
}

/// Query token spelling and preorder links on synthetic trees.
pub(crate) fn navigation(
    kit: impl Instruments,
) -> impl NavigationServicePort + Clone + Send + Sync {
    crate::domain::navigation::factory::new(
        kit.clone(),
        columns(kit.clone()),
        crate::domain::spelling::factory::new(kit),
    )
}

/// Production attribute paths with this test's selected recorder.
pub(crate) fn attribute_paths(
    kit: impl Instruments,
) -> impl AttributePathsServicePort + Clone + Send + Sync {
    crate::domain::attribute_paths::factory::new(
        kit.clone(),
        file_view(
            kit.clone(),
            ryo_provider_fixtures::dictionaries(kit.clone()),
            columns(kit.clone()),
        ),
        columns(kit.clone()),
        ryo_provider_fixtures::cells(kit.clone()),
        navigation(kit.clone()),
        crate::domain::spelling::factory::new(kit),
    )
}

/// Production bindings with this test's selected recorder.
pub(crate) fn bindings(kit: impl Instruments) -> impl BindingsServicePort + Clone + Send + Sync {
    crate::domain::bindings::factory::new(
        kit.clone(),
        file_view(
            kit.clone(),
            ryo_provider_fixtures::dictionaries(kit.clone()),
            columns(kit.clone()),
        ),
        columns(kit.clone()),
        ryo_provider_fixtures::cells(kit.clone()),
        navigation(kit.clone()),
        scopes(kit),
    )
}

/// Production declarations with this test's selected recorder.
pub(crate) fn declarations(
    kit: impl Instruments,
) -> impl DeclarationsServicePort + Clone + Send + Sync {
    crate::domain::declarations::factory::new(
        kit.clone(),
        file_view(
            kit.clone(),
            ryo_provider_fixtures::dictionaries(kit.clone()),
            columns(kit.clone()),
        ),
        columns(kit.clone()),
        ryo_provider_fixtures::cells(kit.clone()),
        DeclarationReaders {
            implementations: implementations(kit.clone()),
            bindings: bindings(kit.clone()),
            references: references(kit.clone()),
            navigation: navigation(kit.clone()),
        },
        scopes(kit.clone()),
        crate::domain::refinements::factory::new(kit),
    )
}

/// Production implementations with this test's selected recorder.
pub(crate) fn implementations(
    kit: impl Instruments,
) -> impl ImplementationsServicePort + Clone + Send + Sync {
    crate::domain::implementations::factory::new(
        kit.clone(),
        columns(kit.clone()),
        navigation(kit.clone()),
        crate::domain::spelling::factory::new(kit),
    )
}

/// Production imports with this test's selected recorder.
pub(crate) fn imports(kit: impl Instruments) -> impl ImportsServicePort + Clone + Send + Sync {
    crate::domain::imports::factory::new(
        kit.clone(),
        file_view(
            kit.clone(),
            ryo_provider_fixtures::dictionaries(kit.clone()),
            columns(kit.clone()),
        ),
        columns(kit.clone()),
        ryo_provider_fixtures::cells(kit.clone()),
        scopes(kit.clone()),
        references(kit.clone()),
        ImportSpelling {
            names: crate::domain::spelling::factory::new(kit.clone()),
            navigation: navigation(kit),
        },
    )
}

/// Production references with this test's selected recorder.
pub(crate) fn references(
    kit: impl Instruments,
) -> impl ReferencesServicePort + Clone + Send + Sync {
    crate::domain::references::factory::new(
        kit.clone(),
        file_view(
            kit.clone(),
            ryo_provider_fixtures::dictionaries(kit.clone()),
            columns(kit.clone()),
        ),
        columns(kit.clone()),
        ryo_provider_fixtures::cells(kit.clone()),
        crate::domain::spelling::factory::new(kit.clone()),
        scopes(kit.clone()),
        navigation(kit),
    )
}

/// Production resolutions with this test's selected recorder.
pub(crate) fn resolutions(
    kit: impl Instruments,
) -> impl ResolutionsServicePort + Clone + Send + Sync {
    crate::domain::resolutions::factory::new(
        kit.clone(),
        file_view(
            kit.clone(),
            ryo_provider_fixtures::dictionaries(kit.clone()),
            columns(kit.clone()),
        ),
        columns(kit.clone()),
        ryo_provider_fixtures::cells(kit.clone()),
        references(kit.clone()),
        declarations(kit.clone()),
        navigation(kit),
    )
}

/// Production string literals with this test's selected recorder.
pub(crate) fn string_literals(
    kit: impl Instruments,
) -> impl StringLiteralsServicePort + Clone + Send + Sync {
    crate::domain::string_literals::factory::new(
        kit.clone(),
        file_view(
            kit.clone(),
            ryo_provider_fixtures::dictionaries(kit.clone()),
            columns(kit.clone()),
        ),
        columns(kit.clone()),
        ryo_provider_fixtures::cells(kit.clone()),
        scopes(kit.clone()),
        navigation(kit),
    )
}

/// Production visibilities with this test's selected recorder.
pub(crate) fn visibilities(
    kit: impl Instruments,
) -> impl VisibilitiesServicePort + Clone + Send + Sync {
    crate::domain::visibilities::factory::new(
        kit.clone(),
        file_view(
            kit.clone(),
            ryo_provider_fixtures::dictionaries(kit.clone()),
            columns(kit.clone()),
        ),
        columns(kit.clone()),
        ryo_provider_fixtures::cells(kit.clone()),
        navigation(kit.clone()),
        crate::domain::spelling::factory::new(kit.clone()),
        declarations(kit),
    )
}
