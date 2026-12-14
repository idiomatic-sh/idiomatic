//! The contracts of the language over its own ports, for this crate's unit tests.

use crate::domain::file_view::types::GoWalk;
use crate::fixtures::contract::QuietKit;
use crate::inbound::use_cases::project::use_case::{ProjectContract, ProjectPorts};
use crate::inbound::use_cases::walk::use_case::WalkPorts;
use crate::outbound::notes::interface::NotesPort;
use crate::outbound::syntax::interface::SyntaxOutboundPort;

/// Use the production factory with quiet instruments for policy and reader checks.
pub(crate) fn linked()
-> Result<ryo_language::LanguageConnection<QuietKit>, ryo_language::FixedNamesError> {
    let kit = QuietKit;
    let dependencies = ryo_language::author::concepts::files::factory::new(kit);
    let dictionaries = ryo_language::DictionaryFactory::new(kit);
    crate::factory::new(
        kit,
        dependencies,
        dictionaries,
        &mut ryo_language::OrdinaryRegistration,
    )
}

/// The `walk` use case over the language's real syntax and notes adapters.
#[must_use = "builds the concrete Go walk for crate unit tests"]
pub(crate) fn walk() -> GoWalk<
    WalkPorts<
        impl SyntaxOutboundPort,
        impl NotesPort,
        QuietKit,
        impl ryo_language::walk::interface::LanguageServicePort + Send + Sync + 'static,
    >,
> {
    crate::factory::build_worker(QuietKit, crate::domain::language::factory::new(QuietKit))
}

/// The `project` use case over the language's real outbound adapters.
#[must_use = "builds the concrete Go project reader for crate unit tests"]
pub(crate) fn project()
-> ProjectContract<impl ProjectPorts, QuietKit, impl ryo_language::Files + Send + Sync> {
    crate::factory::build_project(
        QuietKit,
        ryo_language::author::concepts::files::factory::new(QuietKit),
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
pub(crate) fn selected_walk()
-> impl ryo_language::walk::interface::WalkProviderServicePort<Instruments = QuietKit> {
    crate::factory::build_worker(QuietKit, SelectedFile)
}
