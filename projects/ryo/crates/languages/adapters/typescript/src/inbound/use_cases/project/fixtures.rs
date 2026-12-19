//! Test fixtures for the `project` use case.
use crate::domain::links::types::Linked;
use crate::fixtures::contract::QuietKit;
use crate::outbound::manifest_reading::fixtures::fake::ManifestReadingFake;
use crate::outbound::notes::fixtures::fake::NotesFake;
use crate::types::ProjectPorts;
use ryo_language::author::concepts::project_context::interface::ProjectContextServicePort;
use ryo_language::connection::concepts::manifest::types::ProjectRequest;
use ryo_language::connection::errors::ProjectError;

use ryo_language::project::concepts::provider::interface::ProviderServicePort as ProjectUseCase;
use ryo_language::project::concepts::provider::types::NoPerFileReader as NoPerFileProject;

/// Constructs a fake-backed `ProjectUseCase` for unit testing `project` use-case behavior.
#[must_use = "constructs a fake-backed project use case for unit tests"]
pub(crate) fn fake_project(
    reader: ManifestReadingFake,
    context: impl ProjectContextServicePort + Send + Sync + 'static,
) -> impl ProjectUseCase<Derived = Linked, PerFile = NoPerFileProject> {
    let kit = QuietKit;
    let manifests = crate::domain::manifests::factory::new(kit);
    let packages = crate::domain::packages::factory::new(kit, manifests.clone());
    super::factory::new(
        kit,
        ProjectPorts {
            files: ryo_language::author::concepts::files::factory::new(kit),
            manifests,
            packages: packages.clone(),
            catalogs: crate::domain::catalogs::factory::new(
                kit,
                packages.clone(),
                crate::domain::requirements::factory::new(kit, packages.clone()),
            ),
            links: crate::domain::links::factory::new(
                kit,
                crate::domain::specifiers::factory::new(kit),
                packages,
            ),
            context,

            npm: reader,
            pnpm: ManifestReadingFake::unclaimed(),
            bun: ManifestReadingFake::unclaimed(),
            tsconfig: ManifestReadingFake::unclaimed(),
            notes: NotesFake,
        },
    )
}

/// Runs `ProjectUseCase::resolve` over `request` and returns the count of packages and refusals.
#[must_use = "returns package and refusal counts for assertions"]
pub(crate) fn fake_resolve_counts(
    reader: ManifestReadingFake,
    request: &ProjectRequest<'_>,
) -> Result<(usize, usize), ProjectError> {
    let contract = fake_project(
        reader,
        ryo_language::author::concepts::project_context::factory::new(QuietKit),
    );
    let resolved = ProjectUseCase::resolve(&contract, request)?;
    Ok((
        resolved.derived.packages.entries.len(),
        resolved.refused.len(),
    ))
}
