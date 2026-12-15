//! Test instances of the production language contracts.
use crate::domain::file_view::interface::FileViewServicePort;
use crate::domain::links::types::Linked;
use crate::domain::scopes::interface::ScopesServicePort;
use crate::domain::syntax::types::{OpaqueMacros, ParserScratch};
use crate::fixtures::contract::QuietKit;
use crate::inbound::use_cases::walk::use_case::RustScratch;
use crate::types::RustParser;
use ryo_language::project::interface::ProjectUseCase;
use ryo_language::walk::interface::{
    LanguageServicePort, SyntaxOutboundPort, WalkProviderServicePort,
};
use ryo_language::{
    BuildersService, Cells, CellsService, Decoded, Dictionaries, ElementReads, ElementReadsService,
    ExpansionMarksService, ExpansionRoles, FileTrees, FixedNamesError, Instruments,
    LanguageConnection, NamesService, NoPerFileProject, OrdinaryRegistration, ProjectDependencies,
    ProjectInputsServicePort as _, ShapesService, SourceWords, SymbolTableService, TextRoles,
    TreeLookup, WalkFactoryServicePort, WalkParts, WalkSelection,
};

/// Use the production factory with quiet instruments for policy and reader checks.
pub(crate) fn linked() -> Result<LanguageConnection, FixedNamesError> {
    let kit = QuietKit;
    let dependencies = || ProjectDependencies {
        files: ryo_language::factory::new(kit).files(),
        context: ryo_language::factory::new(kit).context(),
    };
    let dictionaries = ryo_language::testing::dictionaries::factory::new(kit);
    let trees = ryo_language::testing::trees::factory::new(QuietKit);
    let words = dictionaries.clone();
    let lookup = FileTrees::lookup(&trees).clone();
    let selected = ryo_language::factory::new(WalkSelection {
        instruments: QuietKit,
        project: dependencies,
        worker: move |observer: QuietKit| TextRoles {
            dictionaries: words.clone(),
            lookup: lookup.clone(),
            cells: CellsService,
            source: (),
            diagnostics: (),
            relations: ExpansionRoles {
                elements: ElementReadsService,
                decoded: ryo_language::factory::new(observer).decoded(),
                symbols: SymbolTableService,
                names: NamesService,
                builders: BuildersService,
                expansion_marks: ExpansionMarksService,
                shapes: ShapesService,
                index: ryo_language::factory::new(observer).shapes(),
            },
        },
    })
    .registration();
    crate::factory::new(
        kit,
        selected,
        dictionaries,
        &mut OrdinaryRegistration(SymbolTableService, trees),
    )
}

/// The `walk` use case over the language's real syntax and notes adapters.
#[must_use = "builds the concrete Rust walk for crate unit tests"]
pub(crate) fn walk() -> impl WalkProviderServicePort<Instruments = QuietKit, Scratch = RustScratch>
{
    walk_with(QuietKit)
}

/// The production walk with a kit supplied by the unit test.
#[must_use = "builds the Rust walk with the caller's instruments"]
pub(crate) fn walk_with<I>(
    instruments: I,
) -> impl WalkProviderServicePort<Instruments = I, Scratch = RustScratch>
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
            files: ryo_language::factory::new(QuietKit).files(),
            context: ryo_language::factory::new(QuietKit).context(),
        },
    )
}

/// Select a real worker with a separate kit for tree storage.
pub(crate) fn worker<I>(
    kit: I,
    storage: I,
) -> impl WalkProviderServicePort<Instruments = I, Scratch = RustScratch>
where
    I: Instruments,
{
    let words = ryo_language::testing::dictionaries::factory::new(kit.clone());
    let lookup = FileTrees::lookup(&ryo_language::testing::trees::factory::new(storage)).clone();
    let selected = ryo_language::factory::new(WalkSelection {
        instruments: kit.clone(),
        project: (),
        worker: move |observer: I| TextRoles {
            dictionaries: words.clone(),
            lookup: lookup.clone(),
            cells: CellsService,
            source: (),
            diagnostics: (),
            relations: ExpansionRoles {
                elements: ElementReadsService,
                decoded: ryo_language::factory::new(observer.clone()).decoded(),
                symbols: SymbolTableService,
                names: NamesService,
                builders: BuildersService,
                expansion_marks: ExpansionMarksService,
                shapes: ShapesService,
                index: ryo_language::factory::new(observer).shapes(),
            },
        },
    })
    .registration();
    WalkFactoryServicePort::worker(&crate::factory::build_walk(kit, selected))
}

/// Select preorder traversal for a Rust worker.
pub(crate) fn file_view<I>(
    instruments: I,
    dictionaries: impl Dictionaries<Instruments = I>,
    elements: impl ElementReads + Clone + Send + Sync,
) -> impl FileViewServicePort + Clone + Send + Sync
where
    I: Instruments,
{
    crate::domain::file_view::factory::new(instruments, dictionaries, elements, SymbolTableService)
}

/// The syntax adapter, its screening declarations and the decoder shared with numeric readers.
pub(crate) struct RustSyntaxInputs<S, D> {
    /// Parser bound to the worker.
    pub(crate) syntax: S,
    /// Source word coverage declared by the parser.
    pub(crate) source_words: SourceWords,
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
    elements: impl ElementReads + Copy + Send + Sync + 'static,
    cells: impl Cells + Copy + Send + Sync + 'static,
    scopes: impl ScopesServicePort + Clone + Send + Sync + 'static,
    decoded: impl Decoded + Clone + Send + Sync + 'static,
) -> impl WalkProviderServicePort<Instruments = I, Scratch = RustScratch>
where
    I: Instruments,
{
    let RustParser {
        syntax,
        source_words,
    } = crate::outbound::syntax::adapters::ra_ap_syntax::factory::new(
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
        impl TreeLookup,
        impl LanguageServicePort + Send + Sync + 'static,
    >,
    view: impl FileViewServicePort + Clone + Send + Sync + 'static,
    elements: impl ElementReads + Copy + Send + Sync + 'static,
    cells: impl Cells + Copy + Send + Sync + 'static,
    scopes: impl ScopesServicePort + Clone + Send + Sync + 'static,
    RustSyntaxInputs {
        syntax,
        source_words,
        decoded,
    }: RustSyntaxInputs<
        impl SyntaxOutboundPort<I, Scratch = ParserScratch>,
        impl Decoded + Clone + Send + Sync + 'static,
    >,
) -> impl WalkProviderServicePort<Instruments = I, Scratch = RustScratch>
where
    I: Instruments,
{
    crate::inbound::use_cases::walk::factory::new(
        instruments.clone(),
        WalkParts {
            roles: TextRoles {
                dictionaries: (),
                lookup,
                cells,
                source: (),
                diagnostics: (),
                relations: ExpansionRoles {
                    elements,
                    decoded,
                    symbols: SymbolTableService,
                    names: NamesService,
                    builders: BuildersService,
                    expansion_marks: ExpansionMarksService,
                    shapes: ShapesService,
                    index: ryo_language::factory::new(instruments).shapes(),
                },
            },
            constructors: (
                move |_, _, _| RustParser {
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
