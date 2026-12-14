//! Test support local to the `project` use case tests: wiring `ProjectContract` with `ManifestReadingFake`.

use crate::domain::links::{interface::Links as _, service::LinksService};
use crate::domain::modules::{interface::Modules as _, service::ModulesService};
use crate::inbound::use_cases::project::use_case::{ProjectContract, ProjectPorts};
use crate::outbound::manifest_reading::fixtures::fake::ManifestReadingFake;
use crate::outbound::notes::factory::postcard;
use crate::outbound::notes::interface::NotesPort;

/// Test project ports backed by `ManifestReadingFake` and the real postcard notes codec.
pub(crate) struct FakeProjectPorts<N> {
    /// Fake manifest reader.
    manifest: ManifestReadingFake,
    /// Real notes codec.
    notes: N,
}

impl<N> ProjectPorts for FakeProjectPorts<N>
where
    N: NotesPort,
{
    type Manifest = ManifestReadingFake;
    type Notes = N;

    fn manifest(&self) -> &Self::Manifest {
        &self.manifest
    }

    fn notes(&self) -> &Self::Notes {
        &self.notes
    }
}

/// Builds a `ProjectContract` over `ManifestReadingFake` and `postcard`.
#[must_use = "constructs a ProjectContract over ManifestReadingFake for unit tests"]
pub(crate) fn fake_project() -> ProjectContract<
    impl ProjectPorts,
    crate::fixtures::contract::QuietKit,
    impl ryo_language::Files + Send + Sync,
> {
    ProjectContract::new(
        crate::fixtures::contract::QuietKit,
        ryo_language::author::concepts::files::factory::new(crate::fixtures::contract::QuietKit),
        crate::domain::manifests::service::ManifestsService::new(
            crate::fixtures::contract::QuietKit,
        ),
        LinksService.resolver(crate::fixtures::contract::QuietKit),
        ModulesService.assembler(crate::fixtures::contract::QuietKit),
        FakeProjectPorts {
            manifest: ManifestReadingFake,
            notes: postcard(crate::fixtures::contract::QuietKit),
        },
    )
}
