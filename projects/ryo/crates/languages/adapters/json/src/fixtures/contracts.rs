//! The contracts of the JSON language over its own ports, for this crate's unit tests.

use crate::domain::file_view::types::{JsonScratch, ParserScratch};
use crate::fixtures::contract::QuietKit;
use ryo_language::ProjectInputsServicePort as _;
use ryo_language::walk::interface::SyntaxOutboundPort;

/// Use the production factory with quiet instruments for policy and reader checks.
pub(crate) fn linked() -> Result<ryo_language::LanguageConnection, ryo_language::FixedNamesError> {
    let kit = QuietKit;
    let dependencies = ryo_language::ProjectDependencies {
        files: ryo_language::factory::new(kit).files(),
        context: ryo_language::factory::new(kit).context(),
    };
    let dictionaries = ryo_language::testing::dictionaries::factory::new(kit);
    crate::factory::new(
        kit,
        dependencies,
        dictionaries,
        &mut ryo_language::OrdinaryRegistration(
            ryo_language::SymbolTableService,
            ryo_language::testing::trees::factory::new(kit),
        ),
    )
}

/// The `walk` use case over JSON's real `jsonc_parser` syntax adapter.
#[must_use = "builds the concrete JSON walk for crate unit tests"]
pub(crate) fn walk() -> impl ryo_language::walk::interface::WalkProviderServicePort<
    Instruments = QuietKit,
    Scratch = JsonScratch,
> {
    crate::factory::build_worker(
        QuietKit,
        ryo_language::testing::dictionaries::factory::new(QuietKit),
        ryo_language::FileTrees::lookup(&ryo_language::testing::trees::factory::new(QuietKit))
            .clone(),
        crate::domain::language::factory::new(QuietKit),
    )
}

/// The `project` use case for JSON.
#[must_use = "builds the concrete JSON project reader for crate unit tests"]
pub(crate) fn project() -> impl ryo_language::project::interface::ProjectUseCase {
    crate::factory::build_project(
        QuietKit,
        ryo_language::ProjectDependencies {
            files: ryo_language::factory::new(QuietKit).files(),
            context: ryo_language::factory::new(QuietKit).context(),
        },
    )
}

/// Real JSON parser with the fixture kit bound to its source reader.
pub(crate) fn syntax() -> impl SyntaxOutboundPort<QuietKit, Scratch = ParserScratch> {
    crate::factory::build_syntax(
        QuietKit,
        crate::domain::file_view::factory::new(
            QuietKit,
            ryo_language::testing::dictionaries::factory::new(QuietKit),
            crate::domain::syntax::factory::new(
                QuietKit,
                ryo_language::CellsService,
                ryo_language::FileTrees::lookup(&ryo_language::testing::trees::factory::new(
                    QuietKit,
                ))
                .clone(),
            ),
        ),
    )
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
    Scratch = JsonScratch,
> {
    crate::factory::build_worker(
        QuietKit,
        ryo_language::testing::dictionaries::factory::new(QuietKit),
        ryo_language::FileTrees::lookup(&ryo_language::testing::trees::factory::new(QuietKit))
            .clone(),
        SelectedFile,
    )
}
