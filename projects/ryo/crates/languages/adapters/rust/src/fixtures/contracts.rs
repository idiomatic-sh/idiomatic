//! Test instances of the production language contracts.

use crate::fixtures::contract::QuietKit;
use ryo_language::Instruments;
use ryo_language::ProjectInputsServicePort as _;
use ryo_language::walk::interface::WalkProviderServicePort;

/// Use the production factory with quiet instruments for policy and reader checks.
pub(crate) fn linked() -> Result<ryo_language::LanguageConnection, ryo_language::FixedNamesError> {
    let kit = QuietKit;
    let dependencies = || ryo_language::ProjectDependencies {
        files: ryo_language::factory::new(kit).files(),
        context: ryo_language::factory::new(kit).context(),
    };
    let dictionaries = ryo_language::testing::dictionaries::factory::new(kit);
    let trees = ryo_language::testing::trees::factory::new(QuietKit);
    let words = dictionaries.clone();
    let lookup = ryo_language::FileTrees::lookup(&trees).clone();
    let selected = ryo_language::factory::new(ryo_language::WalkSelection {
        instruments: QuietKit,
        project: dependencies,
        worker: move |observer: QuietKit| ryo_language::TextRoles {
            dictionaries: words.clone(),
            lookup: lookup.clone(),
            cells: ryo_language::CellsService,
            source: (),
            diagnostics: (),
            relations: ryo_language::ExpansionRoles {
                elements: ryo_language::ElementReadsService,
                decoded: ryo_language::DecodedService,
                symbols: ryo_language::SymbolTableService,
                names: ryo_language::NamesService,
                builders: ryo_language::BuildersService,
                expansion_marks: ryo_language::ExpansionMarksService,
                shapes: ryo_language::ShapesService,
                index: ryo_language::factory::new(observer).shapes(),
            },
        },
    })
    .registration();
    crate::factory::new(
        kit,
        selected,
        dictionaries,
        &mut ryo_language::OrdinaryRegistration(ryo_language::SymbolTableService, trees),
    )
}

/// The `walk` use case over the language's real syntax and notes adapters.
#[must_use = "builds the concrete Rust walk for crate unit tests"]
pub(crate) fn walk() -> impl WalkProviderServicePort<
    Instruments = QuietKit,
    Scratch = crate::inbound::use_cases::walk::use_case::RustScratch,
> {
    walk_with(QuietKit)
}

/// The production walk with a kit supplied by the unit test.
#[must_use = "builds the Rust walk with the caller's instruments"]
pub(crate) fn walk_with<I>(
    instruments: I,
) -> impl WalkProviderServicePort<
    Instruments = I,
    Scratch = crate::inbound::use_cases::walk::use_case::RustScratch,
>
where
    I: Instruments,
{
    worker(instruments.clone(), instruments)
}

/// The `project` use case over the language's real outbound adapters.
#[must_use = "builds the concrete Rust project reader for crate unit tests"]
pub(crate) fn project() -> impl ryo_language::project::interface::ProjectUseCase<
    Derived = crate::domain::links::types::Linked,
    PerFile = ryo_language::NoPerFileProject,
> {
    crate::factory::build_project(
        QuietKit,
        ryo_language::ProjectDependencies {
            files: ryo_language::factory::new(QuietKit).files(),
            context: ryo_language::factory::new(QuietKit).context(),
        },
    )
}

/// Select a real worker with a separate kit for tree storage.
pub(crate) fn worker<I>(
    kit: I,
    storage: I,
) -> impl WalkProviderServicePort<
    Instruments = I,
    Scratch = crate::inbound::use_cases::walk::use_case::RustScratch,
>
where
    I: Instruments,
{
    let words = ryo_language::testing::dictionaries::factory::new(kit.clone());
    let lookup =
        ryo_language::FileTrees::lookup(&ryo_language::testing::trees::factory::new(storage))
            .clone();
    let selected = ryo_language::factory::new(ryo_language::WalkSelection {
        instruments: kit.clone(),
        project: (),
        worker: move |observer: I| ryo_language::TextRoles {
            dictionaries: words.clone(),
            lookup: lookup.clone(),
            cells: ryo_language::CellsService,
            source: (),
            diagnostics: (),
            relations: ryo_language::ExpansionRoles {
                elements: ryo_language::ElementReadsService,
                decoded: ryo_language::DecodedService,
                symbols: ryo_language::SymbolTableService,
                names: ryo_language::NamesService,
                builders: ryo_language::BuildersService,
                expansion_marks: ryo_language::ExpansionMarksService,
                shapes: ryo_language::ShapesService,
                index: ryo_language::factory::new(observer).shapes(),
            },
        },
    })
    .registration();
    ryo_language::WalkFactoryServicePort::worker(&crate::factory::build_walk(kit, selected))
}

/// Select preorder traversal for a Rust worker.
pub(crate) fn file_view<I>(
    instruments: I,
    dictionaries: impl ryo_language::Dictionaries<Instruments = I>,
    elements: impl ryo_language::ElementReads + Clone + Send + Sync,
) -> impl crate::domain::file_view::interface::FileViewServicePort + Clone + Send + Sync
where
    I: Instruments,
{
    crate::domain::file_view::factory::new(
        instruments,
        dictionaries,
        elements,
        ryo_language::SymbolTableService,
    )
}

/// The syntax adapter, its screening declarations and the decoder shared with numeric readers.
pub(crate) struct RustSyntaxInputs<S, D> {
    /// Parser bound to the worker.
    pub(crate) syntax: S,
    /// Source word coverage declared by the parser.
    pub(crate) source_words: ryo_language::SourceWords,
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
        impl ryo_language::TreeLookup,
        impl ryo_language::walk::interface::LanguageServicePort + Send + Sync + 'static,
    >,
    view: impl crate::domain::file_view::interface::FileViewServicePort + Clone + Send + Sync + 'static,
    elements: impl ryo_language::ElementReads + Copy + Send + Sync + 'static,
    cells: impl ryo_language::Cells + Copy + Send + Sync + 'static,
    scopes: impl crate::domain::scopes::interface::ScopesServicePort + Clone + Send + Sync + 'static,
    decoded: impl ryo_language::Decoded + Clone + Send + Sync + 'static,
) -> impl WalkProviderServicePort<
    Instruments = I,
    Scratch = crate::inbound::use_cases::walk::use_case::RustScratch,
>
where
    I: Instruments,
{
    let crate::types::RustParser {
        syntax,
        source_words,
    } = crate::outbound::syntax::adapters::ra_ap_syntax::factory::new(
        crate::domain::syntax::types::OpaqueMacros(
            &crate::domain::syntax::constants::OPAQUE_MACROS,
        ),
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
        RustSyntaxInputs {
            syntax,
            source_words,
            decoded,
        },
    )
}

/// Bind the selected syntax adapter to the same worker graph as the catalog readers.
pub(crate) fn worker_with_syntax<I>(
    instruments: I,
    RustLanguageInputs { lookup, language }: RustLanguageInputs<
        impl ryo_language::TreeLookup,
        impl ryo_language::walk::interface::LanguageServicePort + Send + Sync + 'static,
    >,
    view: impl crate::domain::file_view::interface::FileViewServicePort + Clone + Send + Sync + 'static,
    elements: impl ryo_language::ElementReads + Copy + Send + Sync + 'static,
    cells: impl ryo_language::Cells + Copy + Send + Sync + 'static,
    scopes: impl crate::domain::scopes::interface::ScopesServicePort + Clone + Send + Sync + 'static,
    RustSyntaxInputs {
        syntax,
        source_words,
        decoded,
    }: RustSyntaxInputs<
        impl ryo_language::walk::interface::SyntaxOutboundPort<
            I,
            Scratch = crate::domain::syntax::types::ParserScratch,
        >,
        impl ryo_language::Decoded + Clone + Send + Sync + 'static,
    >,
) -> impl WalkProviderServicePort<
    Instruments = I,
    Scratch = crate::inbound::use_cases::walk::use_case::RustScratch,
>
where
    I: Instruments,
{
    crate::inbound::use_cases::walk::factory::new(
        instruments.clone(),
        ryo_language::WalkParts {
            roles: ryo_language::TextRoles {
                dictionaries: (),
                lookup,
                cells,
                source: (),
                diagnostics: (),
                relations: ryo_language::ExpansionRoles {
                    elements,
                    decoded,
                    symbols: ryo_language::SymbolTableService,
                    names: ryo_language::NamesService,
                    builders: ryo_language::BuildersService,
                    expansion_marks: ryo_language::ExpansionMarksService,
                    shapes: ryo_language::ShapesService,
                    index: ryo_language::factory::new(instruments).shapes(),
                },
            },
            constructors: (
                move |_, _, _| crate::types::RustParser {
                    syntax,
                    source_words,
                },
                move |_| language,
                crate::domain::syntax::factory::new,
                crate::inbound::use_cases::walk::readers::fills::factory::new,
                crate::outbound::notes::adapters::postcard::factory::new,
                move |_, (), _, _| view,
                crate::domain::fields::factory::new,
                crate::domain::labels::factory::new,
                crate::domain::model::factory::new,
                move |_, _| scopes,
                crate::domain::mention::factory::new,
                crate::domain::refinements::factory::new,
                crate::domain::fact_extraction::factory::new,
                crate::factory::build_readers,
            ),
        },
    )
}
