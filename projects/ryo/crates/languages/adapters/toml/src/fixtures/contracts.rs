//! The contracts of the language over its own ports, for this crate's unit tests.
use crate::domain::file_view::interface::FileViewServicePort;
use crate::domain::file_view::types::{ParserScratch, TomlScratch};
use crate::fixtures::contract::QuietKit;
use ryo_language::walk::interface::{
    LanguageServicePort, SyntaxOutboundPort, WalkProviderServicePort,
};
use ryo_language::{
    CellsService, DiagnosticRowsService, FileTrees, FixedNamesError, Instruments,
    LanguageConnection, OrdinaryRegistration, ProjectDependencies, ProjectInputsServicePort as _,
    Recognition, SourcePath, SourceTextService, SymbolTableService, TextRoles,
    WalkFactoryServicePort, WalkParts, WalkSelection,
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
            source: SourceTextService::owned(observer),
            diagnostics: DiagnosticRowsService::new(observer, words.clone()),
            relations: (),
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

/// The `walk` use case over the language's real `toml_parser` syntax adapter.
#[must_use = "builds the concrete TOML walk for crate unit tests"]
pub(crate) fn walk() -> impl WalkProviderServicePort<Instruments = QuietKit, Scratch = TomlScratch>
{
    worker(QuietKit, QuietKit)
}

/// A caller that selects a single file outside the native extension set.
struct SelectedFile;

impl LanguageServicePort for SelectedFile {
    fn recognizes(&self, path: SourcePath<'_>) -> Recognition {
        if path.as_ref() == "selected.probe" {
            Recognition::Reads
        } else {
            Recognition::Declines
        }
    }
}

/// Keep the production walk's parser, file views and instruments while replacing recognition.
pub(crate) fn selected_walk()
-> impl WalkProviderServicePort<Instruments = QuietKit, Scratch = TomlScratch> {
    let words = ryo_language::testing::dictionaries::factory::new(QuietKit);
    let lookup = FileTrees::lookup(&ryo_language::testing::trees::factory::new(QuietKit)).clone();
    crate::inbound::use_cases::walk::factory::new(
        QuietKit,
        WalkParts {
            roles: TextRoles {
                dictionaries: words.clone(),
                lookup: lookup.clone(),
                cells: CellsService,
                source: SourceTextService::owned(QuietKit),
                diagnostics: DiagnosticRowsService::new(QuietKit, words.clone()),
                relations: (),
            },
            constructors: (
                crate::outbound::syntax::adapters::toml_parser::factory::new,
                |_| SelectedFile,
                crate::domain::syntax::factory::new,
                crate::inbound::use_cases::walk::readers::fills::factory::new,
                crate::domain::file_view::factory::new,
                crate::domain::key_slots::factory::new,
                crate::domain::model::factory::new,
                crate::factory::build_readers,
            ),
        },
    )
}

/// Select a real worker with a separate kit for tree storage.
pub(crate) fn worker<I>(
    kit: I,
    storage: I,
) -> impl WalkProviderServicePort<Instruments = I, Scratch = TomlScratch>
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
            source: SourceTextService::owned(observer.clone()),
            diagnostics: DiagnosticRowsService::new(observer, words.clone()),
            relations: (),
        },
    })
    .registration();
    WalkFactoryServicePort::worker(&crate::factory::build_walk(kit, selected))
}

/// Bind the parser and its UTF-8 source reader to the provider's kit.
pub(crate) fn build_syntax<I>(
    instruments: I,
    view: impl FileViewServicePort<Instruments = I>,
) -> impl SyntaxOutboundPort<I, Scratch = ParserScratch>
where
    I: Instruments,
{
    crate::outbound::syntax::adapters::toml_parser::factory::new(
        instruments.clone(),
        view,
        SourceTextService::owned(instruments),
    )
}
