//! Test fixtures for the `project` use case.

use crate::domain::catalogs::types::{CatalogResolver, RequirementReader};
use crate::domain::links::{service::LinksService, types::LinkResolver};
use crate::domain::packages::service::PackagesService;
use crate::domain::packages::types::PackageAssembler;
use crate::outbound::manifest_reading::fixtures::fake::ManifestReadingFake;
use crate::outbound::notes::fixtures::fake::NotesFake;
use crate::types::ProjectPorts;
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
    super::factory::new(
        crate::fixtures::contract::QuietKit,
        ProjectPorts {
            files: ryo_language::author::concepts::files::factory::new(
                crate::fixtures::contract::QuietKit,
            ),
            manifests: crate::domain::manifests::service::ManifestsService::new(
                crate::fixtures::contract::QuietKit,
            ),
            packages: PackageAssembler {
                declarations: PackagesService,
                instruments: crate::fixtures::contract::QuietKit,
            },
            catalogs: CatalogResolver {
                requirements: RequirementReader {
                    packages: PackagesService,
                },
                instruments: crate::fixtures::contract::QuietKit,
                packages: PackagesService,
            },
            links: LinkResolver {
                instruments: crate::fixtures::contract::QuietKit,
                links: LinksService,
                packages: PackagesService,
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
        ryo_language::author::concepts::project_context::factory::new(
            crate::fixtures::contract::QuietKit,
        ),
    );
    let resolved = ryo_language::project::interface::ProjectUseCase::resolve(&contract, request)?;
    Ok((
        resolved.derived.packages.entries.len(),
        resolved.refused.len(),
    ))
}
