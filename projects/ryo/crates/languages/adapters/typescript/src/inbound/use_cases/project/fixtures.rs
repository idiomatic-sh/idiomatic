//! Test fixtures for the `project` use case.

use crate::domain::catalogs::types::{CatalogResolver, RequirementReader};
use crate::domain::links::{service::LinksService, types::LinkResolver};
use crate::outbound::manifest_reading::fixtures::fake::ManifestReadingFake;
use crate::outbound::notes::fixtures::fake::NotesFake;
use crate::types::ProjectPorts;
use ryo_language::ProjectInputsServicePort as _;
use ryo_language::ProjectRequest;

/// Constructs a fake-backed `ProjectUseCase` for unit testing `project` use-case behavior.
#[must_use = "constructs a fake-backed project use case for unit tests"]
pub(crate) fn fake_project(
    reader: ManifestReadingFake,
    context: impl ryo_language::ProjectContextServicePort + Send + Sync + 'static,
) -> impl ryo_language::project::interface::ProjectUseCase<
    Derived = crate::domain::links::types::Linked,
    PerFile = ryo_language::NoPerFileProject,
> {
    let kit = crate::fixtures::contract::QuietKit;
    let manifests = crate::domain::manifests::factory::new(kit);
    let packages = crate::domain::packages::factory::new(kit, manifests.clone());
    super::factory::new(
        kit,
        ProjectPorts {
            files: ryo_language::factory::new(kit).files(),
            manifests,
            packages: packages.clone(),
            catalogs: CatalogResolver {
                requirements: RequirementReader {
                    packages: packages.clone(),
                },
                instruments: kit,
                packages: packages.clone(),
            },
            links: LinkResolver {
                instruments: kit,
                links: LinksService,
                packages,
            },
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
) -> Result<(usize, usize), ryo_language::ProjectError> {
    let contract = fake_project(
        reader,
        ryo_language::factory::new(crate::fixtures::contract::QuietKit).context(),
    );
    let resolved = ryo_language::project::interface::ProjectUseCase::resolve(&contract, request)?;
    Ok((
        resolved.derived.packages.entries.len(),
        resolved.refused.len(),
    ))
}
