//! Test fixtures for the `project` use case.

use crate::domain::catalogs::types::{CatalogResolver, RequirementReader};
use crate::domain::links::{service::LinksService, types::LinkResolver};
use crate::domain::packages::types::{Fact, ManifestPath, PackageAssembler};
use crate::fixtures::packages;
use crate::inbound::use_cases::project::use_case::{
    ManifestReaders, ProjectContract, ProjectPorts,
};
use crate::outbound::manifest_reading::fixtures::fake::ManifestReadingFake;
use crate::outbound::manifest_reading::interface::ManifestReadingPort as _;
use crate::outbound::notes::fixtures::fake::NotesFake;
use ryo_language::{FilePath, ManifestFile, ManifestName, ProjectRequest, Refused};

/// Single-reader test harness wrapping `ManifestReadingFake` for `project` use-case tests.
#[derive(Debug, Default)]
pub(crate) struct FakeManifestReaders {
    /// Fake manifest reader invoked for claimed manifests.
    pub(crate) reader: ManifestReadingFake,
}

impl ManifestReaders for FakeManifestReaders {
    fn manifests(&self) -> &'static [ManifestName] {
        self.reader.claims()
    }

    fn read_all(
        &self,
        candidates: &[FilePath],
        manifests: &[ManifestFile],
        facts: &mut Vec<Fact>,
        refused: &mut Vec<Refused>,
    ) {
        for manifest in manifests {
            let claimed = self
                .reader
                .claims()
                .iter()
                .any(|name| manifest.path.as_ref().ends_with(<&str>::from(*name)));
            if !claimed {
                continue;
            }
            match self
                .reader
                .declared(crate::outbound::manifest_reading::types::ManifestRequest {
                    manifest,
                    candidates,
                }) {
                Ok(declared) => facts.push(Fact {
                    manifest: ManifestPath(manifest.path.as_ref().into()),
                    about: self.reader.about(manifest),
                    declared,
                }),
                Err(error) => refused.push(Refused {
                    path: manifest.path.clone(),
                    reason: ryo_language::ToolMessage::from(error.to_string()),
                }),
            }
        }
    }
}

/// Constructs a fake-backed `ProjectContract` for unit testing `project` use-case behavior.
#[must_use = "constructs a fake-backed project use case for unit tests"]
pub(crate) fn fake_project(
    reader: ManifestReadingFake,
    files: impl ryo_language::Files + Send + Sync + 'static,
) -> impl ryo_language::project::interface::ProjectUseCase<
    Derived = crate::domain::manifests::interface::ProjectRows<
        crate::fixtures::contracts::QuietReaders,
    >,
    PerFile = ryo_language::NoPerFileProject,
> {
    ProjectContract::new(
        crate::fixtures::contract::QuietKit,
        ProjectPorts {
            rows: crate::domain::manifests::interface::RowParts {
                symbols: ryo_language::SymbolTableService,
                packages: packages(),
                catalogs: crate::domain::catalogs::service::CatalogsService::new(
                    crate::fixtures::contract::QuietKit,
                    packages(),
                    RequirementReader {
                        packages: packages(),
                    },
                ),
                links: LinksService::new(crate::fixtures::contract::QuietKit, packages()),
            },
            files,
            manifests: crate::domain::manifests::service::ManifestsService::new(
                crate::fixtures::contract::QuietKit,
            ),
            packages: PackageAssembler {
                declarations: packages(),
                instruments: crate::fixtures::contract::QuietKit,
            },
            catalogs: CatalogResolver {
                requirements: RequirementReader {
                    packages: packages(),
                },
                instruments: crate::fixtures::contract::QuietKit,
                packages: packages(),
            },
            links: LinkResolver {
                instruments: crate::fixtures::contract::QuietKit,
                links: LinksService::new(crate::fixtures::contract::QuietKit, packages()),
                packages: packages(),
            },
            context: ryo_language::ProjectContextService,
            readers: FakeManifestReaders { reader },
            notes: NotesFake,
        },
    )
}

/// Runs `ProjectContract::resolve` over `request` and returns the count of packages and refusals.
#[must_use = "returns package and refusal counts for assertions"]
pub(crate) fn fake_resolve_counts(
    reader: ManifestReadingFake,
    request: &ProjectRequest<'_>,
) -> Result<(usize, usize), ryo_language::ProjectError> {
    let contract = fake_project(
        reader,
        ryo_language::FilesService::new(crate::fixtures::contract::QuietKit),
    );
    let resolved = ryo_language::project::interface::ProjectUseCase::resolve(&contract, request)?;
    Ok((
        resolved.derived.linked.packages.entries.len(),
        resolved.refused.len(),
    ))
}
