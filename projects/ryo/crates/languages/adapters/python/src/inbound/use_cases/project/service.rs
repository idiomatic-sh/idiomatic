//! Pure manifest-reading orchestration helpers and injected port types for `ProjectContract`.

use crate::domain::links::types::Linked;
use crate::domain::merging::interface::Merging as _;
use crate::domain::merging::service::MergingService;
use crate::domain::packages::types::{FileValidation, ManifestValidations, MetadataDemand};

use crate::domain::packages::types::{
    ManifestPath, Package, PackageSet, PythonManifestRefusal, Reason as Said,
};
use crate::outbound::manifest_reading::types::ManifestRead;
use ryo_language::{FileId, FilePath, ManifestFile, ManifestName, Relation};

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
pub(crate) struct ProjectPorts<R, C, N, I> {
    /// Project link resolution over decoded notes.
    pub(crate) links: crate::domain::links::types::LinkResolver<I>,
    /// File classification, bound at provider construction.
    pub(crate) language: crate::domain::language::service::LanguageService<I>,
    /// Request-scoped manifest reader factory.
    pub(crate) readers: R,
    /// Module context resolver.
    pub(crate) module_context: C,
    /// Per-file note codec.
    pub(crate) notes: N,
    /// Measuring kit for project points.
    pub(crate) instruments: I,
}

/// Classified manifest metadata demand for one project request.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct DemandClassification {
    /// Combined metadata demand mode for files in the request.
    pub(crate) demand: MetadataDemand,
    /// Whether dependency/workspace projection was requested.
    pub(crate) projection: ryo_language::Flag,
    /// Whether manifest validation diagnostics were requested.
    pub(crate) diagnostics: ryo_language::Flag,
}

/// Classifies the manifest metadata demand implied by `wanted` relations.
#[must_use = "returns the metadata demand and whether projection/diagnostics are requested"]
pub(crate) fn classify_demand(wanted: &[Relation]) -> Option<DemandClassification> {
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
pub(crate) fn record_reading(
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
pub(crate) fn check_missing_pyprojects(files: &[FilePath], validation: &mut ManifestValidations) {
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

/// Merges packages and sorts refusals into the initial `Linked` result.
#[must_use = "returns the merged packages and manifest validations"]
pub(crate) fn finalize_packages(
    found: Vec<Package>,
    mut refused: Vec<PythonManifestRefusal>,
    validation: ManifestValidations,
) -> Linked {
    refused.sort_by(|left, right| left.manifest.cmp(&right.manifest));
    Linked {
        packages: PackageSet {
            packages: MergingService.merged(found),
            refused,
        },
        manifest_validation: validation,
        ..Linked::default()
    }
}
