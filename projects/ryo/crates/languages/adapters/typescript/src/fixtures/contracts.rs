//! The contracts of the language over its own ports, for this provider's own unit tests.

use super::contract::QuietKit;
use crate::domain::links::types::Linked;
use crate::domain::syntax_reading::service::SyntaxReadingService;
use ryo_language::WalkFactoryServicePort as _;
use ryo_language::project::interface::ProjectUseCase;

/// Use the production factory with quiet instruments for policy and reader checks.
pub(crate) fn linked()
-> Result<ryo_language::LanguageConnection<QuietKit>, ryo_language::FixedNamesError> {
    linked_with(QuietKit, QuietKit)
}

/// Link the production worker and dictionary with independently chosen instruments.
fn linked_with<I>(
    worker: I,
    storage: I,
) -> Result<ryo_language::LanguageConnection<I>, ryo_language::FixedNamesError>
where
    I: ryo_language::Instruments,
{
    let dependencies = ryo_language::ProjectDependencies {
        files: ryo_language::author::concepts::files::factory::new(worker.clone()),
        context: ryo_language::author::concepts::project_context::factory::new(worker.clone()),
    };
    let dictionaries = ryo_language::DictionaryFactory::new(storage);
    crate::factory::new(
        worker,
        dependencies,
        dictionaries,
        &mut ryo_language::OrdinaryRegistration(ryo_language::SymbolTableService),
    )
}

/// Builds the concrete `WalkProviderServicePort` over TypeScript's real ports and quiet instruments.
#[must_use = "caller walks TypeScript files through this use case"]
pub(crate) fn walk()
-> impl ryo_language::walk::interface::WalkProviderServicePort<Instruments = QuietKit> {
    crate::factory::build_walk(QuietKit, crate::domain::language::factory::new, || {
        SyntaxReadingService
    })
    .worker()
}

/// Builds the concrete `ProjectUseCase` with all four TypeScript manifest adapters.
#[must_use = "caller resolves TypeScript project manifests through this use case"]
pub(crate) fn project() -> impl ProjectUseCase<Derived = Linked> {
    crate::factory::build_project(
        QuietKit,
        ryo_language::ProjectDependencies {
            files: ryo_language::author::concepts::files::factory::new(QuietKit),
            context: ryo_language::author::concepts::project_context::factory::new(QuietKit),
        },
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
    crate::factory::build_walk(QuietKit, |_| SelectedFile, || SyntaxReadingService).worker()
}

/// Bind the worker separately from tree and dictionary storage.
pub(crate) fn probe<I>(worker: I, storage: I) -> super::contract::RelationProbe<I>
where
    I: ryo_language::Instruments,
{
    super::contract::RelationProbe::new(
        linked_with(worker, storage.clone()).expect("link typescript"),
        ryo_language::FileTreeFactory::new(storage),
    )
}
