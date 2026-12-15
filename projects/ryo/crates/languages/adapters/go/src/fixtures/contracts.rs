//! The contracts of the language over its own ports, for this crate's unit tests.

use crate::domain::links::types::Linked;
use crate::fixtures::contract::QuietKit;
use ryo_language::ProjectInputsServicePort as _;
use ryo_language::WalkFactoryServicePort as _;
use ryo_language::project::interface::ProjectUseCase;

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

/// The `walk` use case over the language's real syntax and notes adapters.
#[must_use = "builds the concrete Go walk for crate unit tests"]
pub(crate) fn walk()
-> impl ryo_language::walk::interface::WalkProviderServicePort<Instruments = QuietKit> {
    walk_with(QuietKit)
}

/// Bind the worker recorder to the production Go walk.
pub(crate) fn walk_with<I>(
    worker: I,
) -> impl ryo_language::walk::interface::WalkProviderServicePort<Instruments = I>
where
    I: ryo_language::Instruments,
{
    crate::factory::build_walk(
        worker.clone(),
        ryo_language::testing::dictionaries::factory::new(worker),
        crate::domain::language::factory::new,
        ryo_language::TermsService,
        crate::domain::string_token::factory::new,
    )
    .worker()
}

/// The `project` use case over the language's real outbound adapters.
#[must_use = "builds the concrete Go project reader for crate unit tests"]
pub(crate) fn project()
-> impl ProjectUseCase<Derived = Linked, PerFile = ryo_language::NoPerFileProject> {
    crate::factory::build_project(
        QuietKit,
        ryo_language::ProjectDependencies {
            files: ryo_language::factory::new(QuietKit).files(),
            context: ryo_language::factory::new(QuietKit).context(),
        },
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
    crate::factory::build_walk(
        QuietKit,
        ryo_language::testing::dictionaries::factory::new(QuietKit),
        |_| SelectedFile,
        ryo_language::TermsService,
        crate::domain::string_token::factory::new,
    )
    .worker()
}

/// Bind the production name reader for isolated domain contracts.
pub(crate) fn names()
-> impl crate::domain::go_names::interface::GoNamesServicePort + Clone + Send + Sync + 'static {
    crate::domain::go_names::factory::new(
        QuietKit,
        ryo_language::testing::dictionaries::factory::new(QuietKit),
        ryo_language::TermsService,
        crate::domain::string_token::factory::new(QuietKit),
        crate::domain::literals::factory::new(
            QuietKit,
            crate::domain::literals::service::LiteralsService,
        ),
        crate::domain::scope_lookup::factory::new(QuietKit),
    )
}
