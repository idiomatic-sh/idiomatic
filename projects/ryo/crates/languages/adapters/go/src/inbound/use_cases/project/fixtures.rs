//! Go project reader with a fake manifest parser.
use crate::domain::links::interface::Links as _;
use crate::domain::links::service::LinksService;
use crate::domain::links::types::Linked;
use crate::domain::modules::interface::Modules as _;
use crate::domain::modules::service::ModulesService;
use crate::fixtures::contract::QuietKit;
use crate::outbound::manifest_reading::fixtures::fake::ManifestReadingFake;
use crate::outbound::notes::adapters::postcard;
use ryo_language::project::interface::ProjectUseCase;
use ryo_language::{NoPerFileProject, ProjectDependencies, ProjectInputsServicePort as _};

/// Bind the fake manifest parser and real notes codec for project tests.
#[must_use = "builds the project reader for unit tests"]
pub(super) fn fake_project() -> impl ProjectUseCase<Derived = Linked, PerFile = NoPerFileProject> {
    super::factory::new(
        QuietKit,
        ProjectDependencies {
            files: ryo_language::factory::new(QuietKit).files(),
            context: ryo_language::factory::new(QuietKit).context(),
        },
        crate::domain::manifests::factory::new(QuietKit),
        LinksService.resolver(QuietKit),
        ModulesService.assembler(QuietKit),
        ManifestReadingFake,
        postcard::factory::new(QuietKit),
    )
}
