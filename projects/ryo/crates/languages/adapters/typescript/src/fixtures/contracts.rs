//! The contracts of the language over its own ports, for this provider's own unit tests.

use super::contract::QuietKit;
use crate::domain::file_view::types::TypeScriptWalk;
use crate::domain::links::types::Linked;
use crate::inbound::use_cases::walk::use_case::WalkPorts;
use crate::outbound::notes::interface::NotesPort;
use crate::outbound::syntax::interface::SyntaxOutboundPort;
use ryo_language::project::interface::ProjectUseCase;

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

/// Builds the concrete `WalkProviderServicePort` over TypeScript's real ports and quiet instruments.
#[must_use = "caller walks TypeScript files through this use case"]
pub(crate) fn walk() -> TypeScriptWalk<
    WalkPorts<
        impl SyntaxOutboundPort<QuietKit>,
        impl crate::inbound::use_cases::walk::use_case::EmbeddedReaders,
        impl NotesPort,
        QuietKit,
        impl ryo_language::walk::interface::LanguageServicePort + Send + Sync + 'static,
    >,
> {
    crate::factory::build_worker(QuietKit, crate::domain::language::factory::new(QuietKit))
}

/// Builds the concrete `ProjectUseCase` with all four TypeScript manifest adapters.
#[must_use = "caller resolves TypeScript project manifests through this use case"]
pub(crate) fn project() -> impl ProjectUseCase<Derived = Linked> {
    crate::factory::build_project(
        QuietKit,
        ryo_language::author::concepts::files::factory::new(QuietKit),
    )
}

/// A caller that selects two files outside the native extension set.
struct SelectedFile;

impl ryo_language::walk::interface::LanguageServicePort for SelectedFile {
    fn recognizes(&self, path: ryo_language::SourcePath<'_>) -> ryo_language::Recognition {
        if matches!(path.as_ref(), "selected.probe" | "selected.vue") {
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
