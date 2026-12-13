//! Manifest reading for `ProjectContract`, from classifying demand through collecting adapter results.

use crate::domain::links::types::Linked;

use crate::domain::packages::types::{
    FileValidation, ManifestPath, ManifestValidations, MetadataDemand, Package, PackageSet,
    PythonManifestRefusal, Reason as Said,
};
use crate::outbound::manifest_reading::types::ManifestRead;
use crate::types::PythonPoint;
use ryo_language::{
    CountName, FileId, FilePath, Instruments, ManifestFile, ManifestName, MeasurementCount,
    PointName, ProjectDependency, ProjectRequest, Relation,
};

/// Builds request-scoped manifest readers and invokes matching adapters without trait-object erasure.
pub(crate) trait ReaderFactory: Send + Sync {
    /// Manifest basenames recognized by this factory's adapters.
    fn manifests(&self) -> &'static [ManifestName];

    /// Calls `demand_of` for each manifest in `available` and returns all matching adapter readings.
    fn read_all(
        &self,
        available: &[ManifestFile],
        demand_of: &mut impl FnMut(&ManifestFile) -> Option<MetadataDemand>,
        on_reading: &mut impl FnMut(&ManifestFile, ManifestRead),
    );
}

/// Collaborator ports injected into `ProjectContract::new`.
pub(crate) struct ProjectPorts<R, C, N, I: Instruments, M, L, S, D, P, X> {
    /// Manifest demand.
    pub(crate) manifests: M,
    /// Import resolution.
    pub(crate) links: L,
    /// Namespace membership.
    pub(crate) namespace: S,
    /// Package dependency rows.
    pub(crate) dependencies: D,
    /// Workspace and placement rows.
    pub(crate) packages: P,
    /// Observed entry lookup and receipts.
    pub(crate) context: X,
    /// File classification, bound at provider construction.
    pub(crate) language:
        <crate::types::PythonSemantics as crate::types::SemanticProvider<I>>::Language,
    /// Manifest discovery and reading.
    pub(crate) reading: R,
    /// Module context resolver.
    pub(crate) module_context: C,
    /// Per-file note codec.
    pub(crate) notes: N,
    /// Measuring kit for project points.
    pub(crate) instruments: I,
}

/// Manifest reading outputs bundled with all consulted manifest dependencies.
#[derive(Default)]
pub(crate) struct ReadPackages {
    /// Linked package and validation data.
    pub(crate) linked: Linked,
    /// Manifest dependencies consulted during reading (such as `-r` includes).
    pub(crate) consulted: Vec<ProjectDependency>,
}

/// Discovers and reads the manifests required by a project request.
pub(crate) trait ManifestReading: Send + Sync {
    /// Manifest basenames recognized by the selected readers.
    fn manifests(&self) -> &'static [ManifestName];

    /// Reads packages and tracks every consulted manifest.
    fn read_packages(&self, request: &ProjectRequest<'_>) -> ReadPackages;
}

/// Combines adapter readings under the configured package merging policy.
pub(crate) struct ManifestReadingService<R, G, I> {
    /// Factories for the selected manifest formats.
    readers: R,
    /// Policy for combining package declarations by directory.
    merging: G,
    /// Provider measurements for manifest reads.
    instruments: I,
}

impl<R, G, I: Instruments> ManifestReadingService<R, G, I> {
    /// Bind readers, merge policy and measurements at provider construction.
    pub(crate) const fn new(readers: R, merging: G, instruments: I) -> Self {
        Self {
            readers,
            merging,
            instruments,
        }
    }
}

impl<R, G, I> ManifestReading for ManifestReadingService<R, G, I>
where
    R: ReaderFactory,
    I: Instruments,
    G: crate::domain::merging::interface::Merging + Send + Sync,
{
    fn manifests(&self) -> &'static [ManifestName] {
        self.readers.manifests()
    }

    fn read_packages(&self, request: &ProjectRequest<'_>) -> ReadPackages {
        let Some(classification) = classify_demand(request.wanted) else {
            return ReadPackages::default();
        };
        let demand = classification.demand;
        let projection_wanted = classification.projection == ryo_language::Flag::Raised;
        let diagnostics_wanted = classification.diagnostics == ryo_language::Flag::Raised;
        let mark = self
            .instruments
            .enter(PointName::from(PythonPoint::ProjectManifest));
        let mut validation = ManifestValidations::default();
        let mut found = Vec::new();
        let mut refused = Vec::new();
        let mut consulted = Vec::new();
        let mut read_count = 0_u64;

        let mut demand_for = |manifest: &ManifestFile| -> Option<MetadataDemand> {
            if request.files.contains(&manifest.path) {
                Some(demand)
            } else if projection_wanted {
                Some(MetadataDemand::Projection)
            } else {
                None
            }
        };
        let mut on_reading = |manifest: &ManifestFile, mut reading: ManifestRead| {
            read_count = read_count.saturating_add(1_u64);
            consulted.append(&mut reading.consulted);
            record_reading(
                request.files,
                manifest,
                reading,
                &mut found,
                &mut refused,
                &mut validation,
            );
        };
        self.readers
            .read_all(request.manifests, &mut demand_for, &mut on_reading);
        if diagnostics_wanted {
            check_missing_pyprojects(request.files, &mut validation);
        }
        self.instruments.leave(
            mark,
            &[MeasurementCount {
                name: CountName::from(crate::domain::language::constants::COUNT_MANIFESTS),
                value: read_count.into(),
            }],
        );
        refused.sort_by(|left, right| left.manifest.cmp(&right.manifest));
        ReadPackages {
            linked: Linked {
                packages: PackageSet {
                    packages: self.merging.merged(found),
                    refused,
                },
                manifest_validation: validation,
                ..Linked::default()
            },
            consulted,
        }
    }
}

/// Classified manifest metadata demand for one project request.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct DemandClassification {
    /// Combined metadata demand mode for files in the request.
    demand: MetadataDemand,
    /// Whether dependency/workspace projection was requested.
    projection: ryo_language::Flag,
    /// Whether manifest validation diagnostics were requested.
    diagnostics: ryo_language::Flag,
}

/// Classifies the manifest metadata demand implied by `wanted` relations.
#[must_use = "returns the metadata demand and whether projection/diagnostics are requested"]
fn classify_demand(wanted: &[Relation]) -> Option<DemandClassification> {
    let projection_wanted = wanted.iter().any(|relation| {
        matches!(
            relation,
            Relation::PackageDependency
                | Relation::WorkspaceMember
                | Relation::SourceDependency
                | Relation::FilePackage
                | Relation::AnalyzedSource
        )
    });
    let diagnostics_wanted = wanted.contains(&Relation::ManifestDiagnostic);
    let demand = match (projection_wanted, diagnostics_wanted) {
        (true, true) => MetadataDemand::Both,
        (true, false) => MetadataDemand::Projection,
        (false, true) => MetadataDemand::Diagnostics,
        (false, false) => return None,
    };
    Some(DemandClassification {
        demand,
        projection: if projection_wanted {
            ryo_language::Flag::Raised
        } else {
            ryo_language::Flag::Lowered
        },
        diagnostics: if diagnostics_wanted {
            ryo_language::Flag::Raised
        } else {
            ryo_language::Flag::Lowered
        },
    })
}

/// Records one manifest adapter reading into `found`, `refused`, and `validation`.
fn record_reading(
    files: &[FilePath],
    manifest: &ManifestFile,
    reading: ManifestRead,
    found: &mut Vec<Package>,
    refused: &mut Vec<PythonManifestRefusal>,
    validation: &mut ManifestValidations,
) {
    if let Some(result) = reading.validation
        && let Some(index) = files.iter().position(|file| file == &manifest.path)
    {
        if let Ok(index) = u32::try_from(index) {
            validation.files.push(FileValidation {
                file: FileId::from(index),
                validation: result,
            });
        } else {
            validation.incomplete.push(Said(
                crate::domain::packages::constants::FILE_IDENTITY_EXCEEDS_CATALOG.into(),
            ));
        }
    }
    match reading.declaration {
        Some(Ok(declared)) => found.push(Package {
            manifest: ManifestPath(manifest.path.as_ref().into()),
            declared,
        }),
        Some(Err(error))
            if !refused
                .iter()
                .any(|each| each.manifest.0.as_ref() == manifest.path.as_ref()) =>
        {
            refused.push(PythonManifestRefusal {
                manifest: ManifestPath(manifest.path.as_ref().into()),
                reason: Said(error.to_string().into()),
            });
        }
        Some(Err(_)) | None => {}
    }
}

/// Marks any `pyproject.toml` file in `files` not observed by a metadata validator as incomplete.
fn check_missing_pyprojects(files: &[FilePath], validation: &mut ManifestValidations) {
    for (index, file) in files.iter().enumerate() {
        if file.as_ref().rsplit('/').next() == Some(crate::domain::packages::constants::PYPROJECT)
            && !validation.files.iter().any(|observed| {
                matches!(
                    usize::try_from(u32::from(observed.file)),
                    Ok(position) if position == index
                )
            })
        {
            validation.incomplete.push(Said(
                format!(
                    "{}{}",
                    crate::domain::packages::constants::VALIDATOR_DID_NOT_OBSERVE,
                    file.as_ref()
                )
                .into(),
            ));
        }
    }
}
