//! The contracts of the language over its own ports, for this crate's unit tests.

use crate::domain::file_view::interface::FileView as _;
use crate::domain::file_view::service::FileViewService;
use crate::domain::file_view::types::TomlWalk;
use crate::fixtures::contract::QuietKit;
use crate::inbound::use_cases::walk::use_case::WalkPorts;
use crate::outbound::syntax::interface::SyntaxPort;

/// The `walk` use case over the language's real `toml_parser` syntax adapter.
#[must_use = "builds the concrete TOML walk for crate unit tests"]
pub(crate) fn walk() -> TomlWalk<
    WalkPorts<
        impl SyntaxPort<QuietKit>,
        QuietKit,
        impl ryo_language::walk::interface::LanguageServicePort,
    >,
    QuietKit,
> {
    TomlWalk {
        views: FileViewService.opener(QuietKit),
        ports: WalkPorts {
            language: crate::domain::language::factory::new(QuietKit),
            syntax: crate::build_syntax(QuietKit),
            instruments: QuietKit,
        },
    }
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
pub(crate) fn selected_walk() -> impl ryo_language::walk::interface::WalkUseCase {
    let selected = crate::build_walk(QuietKit);
    TomlWalk {
        views: selected.views,
        ports: WalkPorts {
            language: SelectedFile,
            syntax: selected.ports.syntax,
            instruments: selected.ports.instruments,
        },
    }
}
