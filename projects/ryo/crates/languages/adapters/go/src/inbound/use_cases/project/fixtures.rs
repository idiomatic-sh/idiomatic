//! Go project reader with a fake manifest parser.

use crate::domain::links::types::Linked;
use crate::fixtures::contract::QuietKit;
use crate::outbound::manifest_reading::fixtures::fake::ManifestReadingFake;
use crate::outbound::notes::adapters::postcard;
use ryo_language::author::types::ProjectDependencies;
use ryo_language::project::concepts::provider::interface::ProviderServicePort;
use ryo_language::project::concepts::provider::types::NoPerFileReader as NoPerFileProject;
/// Bind the fake manifest parser and real notes codec for project tests.
#[must_use = "builds the project reader for unit tests"]
pub(super) fn fake_project()
-> impl ProviderServicePort<Derived = Linked, PerFile = NoPerFileProject> {
    let modules = crate::domain::modules::factory::new(QuietKit);
    super::factory::new(
        QuietKit,
        ProjectDependencies {
            files: ryo_language::author::concepts::files::factory::new(QuietKit),
            context: ryo_language::author::concepts::project_context::factory::new(QuietKit),
        },
        crate::domain::manifests::factory::new(QuietKit),
        crate::domain::links::factory::new(QuietKit, modules.clone()),
        modules,
        ManifestReadingFake,
        postcard::factory::new(QuietKit),
    )
}
