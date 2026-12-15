//! The contracts of the language over its own ports, for this crate's unit tests.

use crate::domain::file_view::types::TomlScratch;
use crate::fixtures::contract::QuietKit;
use ryo_language::ProjectInputsServicePort as _;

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
            source: ryo_language::SourceTextService::owned(observer),
            diagnostics: ryo_language::DiagnosticRowsService::new(observer, words.clone()),
            relations: (),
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

/// The `walk` use case over the language's real `toml_parser` syntax adapter.
#[must_use = "builds the concrete TOML walk for crate unit tests"]
pub(crate) fn walk() -> impl ryo_language::walk::interface::WalkProviderServicePort<
    Instruments = QuietKit,
    Scratch = TomlScratch,
> {
    worker(QuietKit, QuietKit)
}

/// A caller that selects a single file outside the native extension set.
struct SelectedFile;

impl ryo_language::walk::interface::LanguageServicePort for SelectedFile {
    fn recognizes(&self, path: ryo_language::SourcePath<'_>) -> ryo_language::Recognition {
        if path.as_ref() == "selected.probe" {
            ryo_language::Recognition::Reads
        } else {
            ryo_language::Recognition::Declines
        }
    }
}

/// Keep the production walk's parser, file views and instruments while replacing recognition.
pub(crate) fn selected_walk() -> impl ryo_language::walk::interface::WalkProviderServicePort<
    Instruments = QuietKit,
    Scratch = TomlScratch,
> {
    let words = ryo_language::testing::dictionaries::factory::new(QuietKit);
    let lookup =
        ryo_language::FileTrees::lookup(&ryo_language::testing::trees::factory::new(QuietKit))
            .clone();
    crate::inbound::use_cases::walk::factory::new(
        QuietKit,
        ryo_language::WalkParts {
            roles: ryo_language::TextRoles {
                dictionaries: words.clone(),
                lookup: lookup.clone(),
                cells: ryo_language::CellsService,
                source: ryo_language::SourceTextService::owned(QuietKit),
                diagnostics: ryo_language::DiagnosticRowsService::new(QuietKit, words.clone()),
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
) -> impl ryo_language::walk::interface::WalkProviderServicePort<Instruments = I, Scratch = TomlScratch>
where
    I: ryo_language::Instruments,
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
            source: ryo_language::SourceTextService::owned(observer.clone()),
            diagnostics: ryo_language::DiagnosticRowsService::new(observer, words.clone()),
            relations: (),
        },
    })
    .registration();
    ryo_language::WalkFactoryServicePort::worker(&crate::factory::build_walk(kit, selected))
}

/// Bind the parser and its UTF-8 source reader to the provider's kit.
pub(crate) fn build_syntax<I>(
    instruments: I,
    view: impl crate::domain::file_view::interface::FileViewServicePort<Instruments = I>,
) -> impl ryo_language::walk::interface::SyntaxOutboundPort<
    I,
    Scratch = crate::domain::file_view::types::ParserScratch,
>
where
    I: ryo_language::Instruments,
{
    crate::outbound::syntax::adapters::toml_parser::factory::new(
        instruments.clone(),
        view,
        ryo_language::SourceTextService::owned(instruments),
    )
}
