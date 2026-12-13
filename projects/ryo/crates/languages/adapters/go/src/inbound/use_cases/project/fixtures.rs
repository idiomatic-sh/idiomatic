//! Test support local to the `project` use case tests: wiring `ProjectContract` with `ManifestReadingFake`.

use crate::inbound::use_cases::project::use_case::ProjectPorts;
use crate::outbound::manifest_reading::fixtures::fake::ManifestReadingFake;
use crate::outbound::notes::factory::postcard;
use crate::outbound::notes::interface::NotesOutboundPort;

/// Test project ports backed by `ManifestReadingFake` and the real postcard notes codec.
pub(crate) struct FakeProjectPorts<N> {
    /// Project role classifier.
    files: ryo_language::FilesService<crate::fixtures::contract::QuietKit>,
    /// Fake manifest reader.
    manifest: ManifestReadingFake,
    /// Real notes codec.
    notes: N,
}

impl<N> ProjectPorts for FakeProjectPorts<N>
where
    N: NotesOutboundPort,
{
    type Files = ryo_language::FilesService<crate::fixtures::contract::QuietKit>;
    fn files(&self) -> &Self::Files {
        &self.files
    }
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
pub(crate) fn fake_project()
-> crate::GoProject<impl ProjectPorts, crate::fixtures::contract::QuietKit> {
    crate::project_over(
        crate::fixtures::contract::QuietKit,
        FakeProjectPorts {
            files: ryo_language::FilesService::new(crate::fixtures::contract::QuietKit),
            manifest: ManifestReadingFake,
            notes: postcard(crate::fixtures::contract::QuietKit),
        },
    )
}
