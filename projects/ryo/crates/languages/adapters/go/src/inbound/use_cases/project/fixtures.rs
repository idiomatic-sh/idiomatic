//! Go project reader with a fake manifest parser.

use crate::domain::links::types::Linked;
use crate::domain::links::{interface::Links as _, service::LinksService};
use crate::domain::modules::{interface::Modules as _, service::ModulesService};
use crate::outbound::manifest_reading::fixtures::fake::ManifestReadingFake;
use crate::outbound::notes::factory::postcard;
use ryo_language::project::interface::ProjectUseCase;

/// Bind the fake manifest parser and real notes codec for project tests.
#[must_use = "builds the project reader for unit tests"]
pub(super) fn fake_project()
-> impl ProjectUseCase<Derived = Linked, PerFile = ryo_language::NoPerFileProject> {
    super::factory::new(
        crate::fixtures::contract::QuietKit,
        ryo_language::ProjectDependencies {
            files: ryo_language::author::concepts::files::factory::new(
                crate::fixtures::contract::QuietKit,
            ),
            context: ryo_language::author::concepts::project_context::factory::new(
                crate::fixtures::contract::QuietKit,
            ),
        },
        crate::domain::manifests::service::ManifestsService::new(
            crate::fixtures::contract::QuietKit,
        ),
        LinksService.resolver(crate::fixtures::contract::QuietKit),
        ModulesService.assembler(crate::fixtures::contract::QuietKit),
        ManifestReadingFake,
        postcard(crate::fixtures::contract::QuietKit),
    )
}
