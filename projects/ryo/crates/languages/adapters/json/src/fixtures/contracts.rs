//! The contracts of the JSON language over its own ports, for this crate's unit tests.

use crate::domain::file_view::types::JsonWalk;
use crate::fixtures::contract::QuietKit;
use crate::inbound::use_cases::project::use_case::ProjectContract;
use crate::inbound::use_cases::walk::use_case::WalkPorts;
use crate::outbound::syntax::interface::SyntaxPort;

/// The `walk` use case over JSON's real `jsonc_parser` syntax adapter.
#[must_use = "builds the concrete JSON walk for crate unit tests"]
pub(crate) fn walk() -> JsonWalk<
    WalkPorts<
        impl SyntaxPort<QuietKit>,
        QuietKit,
        impl ryo_language::walk::interface::LanguageServicePort + Send + Sync + 'static,
    >,
    QuietKit,
> {
    crate::build_walk(QuietKit)
}

/// The `project` use case for JSON.
#[must_use = "builds the concrete JSON project reader for crate unit tests"]
pub(crate) fn project() -> ProjectContract<QuietKit, impl ryo_language::Files + Send + Sync> {
    ProjectContract::new(
        QuietKit,
        ryo_language::author::concepts::files::factory::new(QuietKit),
    )
}

/// Real JSON parser with the fixture kit bound to its source reader.
pub(crate) fn syntax() -> impl SyntaxPort<QuietKit> {
    walk().ports.syntax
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
pub(crate) fn selected_walk() -> impl ryo_language::walk::interface::WalkUseCase<
    Instruments = QuietKit,
    Scratch = crate::domain::file_view::types::JsonScratch,
> {
    let selected = crate::build_walk(QuietKit);
    JsonWalk {
        views: selected.views,
        ports: WalkPorts {
            language: SelectedFile,
            model: selected.ports.model,
            syntax: selected.ports.syntax,
            instruments: selected.ports.instruments,
        },
    }
}
