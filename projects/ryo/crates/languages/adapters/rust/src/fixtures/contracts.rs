//! Test instances of the production language contracts.

use crate::fixtures::contract::QuietKit;
use ryo_language::Instruments;
use ryo_language::ProjectInputsServicePort as _;
use ryo_language::walk::interface::WalkProviderServicePort;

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
#[must_use = "builds the concrete Rust walk for crate unit tests"]
pub(crate) fn walk() -> impl WalkProviderServicePort<
    Instruments = QuietKit,
    Scratch = crate::inbound::use_cases::walk::use_case::RustScratch,
> {
    walk_with(QuietKit)
}

/// The production walk with a kit supplied by the unit test.
#[must_use = "builds the Rust walk with the caller's instruments"]
pub(crate) fn walk_with<I>(
    instruments: I,
) -> impl WalkProviderServicePort<
    Instruments = I,
    Scratch = crate::inbound::use_cases::walk::use_case::RustScratch,
>
where
    I: Instruments,
{
    crate::factory::build_worker(
        instruments.clone(),
        crate::types::RustLanguageInputs {
            lookup: ryo_language::FileTrees::lookup(&ryo_language::testing::trees::factory::new(
                instruments.clone(),
            ))
            .clone(),
            language: crate::domain::language::factory::new(instruments.clone()),
        },
        crate::factory::file_view(
            instruments.clone(),
            ryo_language::testing::dictionaries::factory::new(instruments),
            ryo_language::ElementReadsService,
        ),
        ryo_language::ElementReadsService,
        ryo_language::CellsService,
        crate::domain::scopes::service::ScopesService,
        ryo_language::DecodedService,
    )
}

/// The `project` use case over the language's real outbound adapters.
#[must_use = "builds the concrete Rust project reader for crate unit tests"]
pub(crate) fn project() -> impl ryo_language::project::interface::ProjectUseCase<
    Derived = crate::domain::links::types::Linked,
    PerFile = ryo_language::NoPerFileProject,
> {
    crate::factory::build_project(
        QuietKit,
        ryo_language::ProjectDependencies {
            files: ryo_language::factory::new(QuietKit).files(),
            context: ryo_language::factory::new(QuietKit).context(),
        },
    )
}
