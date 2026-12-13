//! The `project` use case: implements `ryo_language::project::interface::ProjectUseCase`. JSON
//! names no manifest, reads nothing at repository scope, and answers every manifest relation of
//! ryo's catalog as absent.

use crate::domain::language::constants::MANIFESTS;
use ryo_language::project::interface::ProjectUseCase;
use ryo_language::{
    AbsenceCause, AnalyzedSource, FilePackage, Files, ManifestDiagnostic, ManifestName,
    ManifestReader, ModuleIdentity, NoPerFileProject, PackageDependency, PrimaryFileRole,
    ProjectError, ProjectNamespaceMembership, ProjectRequest, Resolved, SourceDependency,
    SourcePath, Support, WorkspaceMember,
};

/// `project`, implementing `ryo_language::project::interface::ProjectUseCase`.
#[derive(Clone, Debug)]
pub(crate) struct ProjectContract<I, F> {
    /// The instrument kit supplied by the language composition root.
    instruments: I,
    /// File role policy selected by the provider.
    files: F,
}

impl<I, F: Files> ProjectContract<I, F> {
    /// Constructs the stateless JSON project reader.
    #[must_use = "constructs the JSON project use case"]
    pub(crate) const fn new(instruments: I, files: F) -> Self {
        Self { instruments, files }
    }
}

impl<I: ryo_language::Instruments, F: Files + Send + Sync + 'static> ProjectUseCase
    for ProjectContract<I, F>
{
    type Worker<Kit: ryo_language::Instruments> = Kit;
    type Derived = ();
    type PerFile = NoPerFileProject;

    fn per_file(&self) -> ryo_language::PerFileHandle<'_, Self::PerFile> {
        ryo_language::PerFileHandle::Unsupported
    }

    fn manifests(&self) -> &'static [ManifestName] {
        MANIFESTS
    }

    fn primary_role(&self, path: SourcePath<'_>) -> PrimaryFileRole {
        self.instruments.measure(
            ryo_language::PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(ProjectContract.primary_role)
            )),
            || {
                self.files
                    .primary_role_from_manifests(path, self.manifests().iter().copied())
            },
        )
    }

    fn entry_source(&self) -> ryo_language::ProjectEntrySource<'_, Self> {
        ryo_language::ProjectEntrySource::Absent
    }

    fn resolve(&self, request: &ProjectRequest<'_>) -> Result<Resolved<()>, ProjectError> {
        Ok(Resolved {
            observed_entries: request.observed_entries.as_slice().to_vec(),
            refused: Vec::new(),
            unlisted: Vec::new(),
            consulted: Vec::new(),
            derived: (),
        })
    }

    fn package_dependency<Worker>(&self) -> Support<ManifestReader<PackageDependency, (), Worker>>
    where
        Worker: ryo_language::Instruments,
    {
        // standard: RFC 8259 (STD 90), section 2: a JSON text is one value, and the standard names no project manifest.
        Support::absent(AbsenceCause::NoManifests)
    }

    fn workspace_member<Worker>(&self) -> Support<ManifestReader<WorkspaceMember, (), Worker>>
    where
        Worker: ryo_language::Instruments,
    {
        // standard: RFC 8259 (STD 90), section 2: a JSON text is one value, and the standard names no project manifest.
        Support::absent(AbsenceCause::NoManifests)
    }

    fn source_dependency<Worker>(&self) -> Support<ManifestReader<SourceDependency, (), Worker>>
    where
        Worker: ryo_language::Instruments,
    {
        // standard: RFC 8259 (STD 90), section 2: a JSON text is one value, and the standard names no project manifest.
        Support::absent(AbsenceCause::NoManifests)
    }

    fn manifest_diagnostic<Worker>(&self) -> Support<ManifestReader<ManifestDiagnostic, (), Worker>>
    where
        Worker: ryo_language::Instruments,
    {
        // standard: RFC 8259 (STD 90), section 2: a JSON text is one value, and the standard names no project manifest.
        Support::absent(AbsenceCause::NoManifests)
    }

    fn module_identity<Worker>(&self) -> Support<ManifestReader<ModuleIdentity, (), Worker>>
    where
        Worker: ryo_language::Instruments,
    {
        Support::absent(AbsenceCause::NotYetRead)
    }

    fn project_namespace_membership<Worker>(
        &self,
    ) -> Support<ManifestReader<ProjectNamespaceMembership, (), Worker>>
    where
        Worker: ryo_language::Instruments,
    {
        // standard: RFC 8259 (STD 90), section 2: a JSON text is one value, and the standard names no project manifest.
        Support::absent(AbsenceCause::NoManifests)
    }

    fn file_package<Worker>(&self) -> Support<ManifestReader<FilePackage, (), Worker>>
    where
        Worker: ryo_language::Instruments,
    {
        // standard: RFC 8259 (STD 90), section 2: a JSON text is one value, and the standard names no project manifest.
        Support::absent(AbsenceCause::NoManifests)
    }

    fn analyzed_source<Worker>(&self) -> Support<ManifestReader<AnalyzedSource, (), Worker>>
    where
        Worker: ryo_language::Instruments,
    {
        // standard: RFC 8259 (STD 90), section 2: a JSON text is one value, and the standard names no project manifest.
        Support::absent(AbsenceCause::NoManifests)
    }
}
