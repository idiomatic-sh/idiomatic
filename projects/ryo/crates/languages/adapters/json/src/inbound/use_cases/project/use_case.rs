//! The `project` use case: implements `ryo_language::project::interface::ProjectUseCase`. JSON
//! names no manifest, reads nothing at repository scope, and answers every manifest relation of
//! ryo's catalog as absent.

use crate::domain::language::constants::MANIFESTS;
use ryo_language::project::interface::ProjectUseCase;
use ryo_language::{
    AbsenceCause, AnalyzedSource, Bytes, FileId, FilePackage, Files as _, FilesService,
    ManifestDiagnostic, ManifestName, ManifestReader, ModuleIdentity, ObservedEntries,
    PackageDependency, PrimaryFileRole, ProjectEntries, ProjectError, ProjectNamespaceMembership,
    ProjectRequest, Resolved, RowWriter, SourceDependency, SourcePath, Support, Symbols,
    WorkspaceMember, absent,
};

/// `project`, implementing `ryo_language::project::interface::ProjectUseCase`.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct ProjectContract;

impl ProjectContract {
    /// Constructs the stateless JSON project reader.
    #[must_use = "constructs the JSON project use case"]
    pub(crate) const fn new() -> Self {
        Self
    }
}

impl ProjectUseCase for ProjectContract {
    type Derived = ();

    fn file_entries(
        &self,
        _request: &ProjectRequest,
        _file: FileId,
        _bytes: &Bytes,
        _out: &mut ProjectEntries,
    ) {
    }

    fn file_rows(
        &self,
        _request: &ProjectRequest,
        _file: FileId,
        _bytes: &Bytes,
        _observed: &ObservedEntries,
        _symbols: &mut Symbols,
        _rows: &mut impl RowWriter,
    ) -> Result<Resolved, ProjectError> {
        Err(ProjectError::Unsupported)
    }

    fn manifests(&self) -> &'static [ManifestName] {
        MANIFESTS
    }

    fn primary_role(&self, path: SourcePath<'_>) -> PrimaryFileRole {
        FilesService.primary_role_from_manifests(path, self.manifests().iter().copied())
    }

    fn project_entries(&self, _request: &ProjectRequest, _out: &mut ProjectEntries) {}

    fn resolve(&self, request: &ProjectRequest) -> Result<Resolved<()>, ProjectError> {
        Ok(Resolved {
            observed_entries: request.observed_entries.as_slice().to_vec(),
            refused: Vec::new(),
            unlisted: Vec::new(),
            consulted: Vec::new(),
            derived: (),
        })
    }

    fn package_dependency(&self) -> Support<ManifestReader<PackageDependency, ()>> {
        // standard: RFC 8259 (STD 90), section 2: a JSON text is one value, and the standard names no project manifest.
        absent(AbsenceCause::NoManifests)
    }

    fn workspace_member(&self) -> Support<ManifestReader<WorkspaceMember, ()>> {
        // standard: RFC 8259 (STD 90), section 2: a JSON text is one value, and the standard names no project manifest.
        absent(AbsenceCause::NoManifests)
    }

    fn source_dependency(&self) -> Support<ManifestReader<SourceDependency, ()>> {
        // standard: RFC 8259 (STD 90), section 2: a JSON text is one value, and the standard names no project manifest.
        absent(AbsenceCause::NoManifests)
    }

    fn manifest_diagnostic(&self) -> Support<ManifestReader<ManifestDiagnostic, ()>> {
        // standard: RFC 8259 (STD 90), section 2: a JSON text is one value, and the standard names no project manifest.
        absent(AbsenceCause::NoManifests)
    }

    fn module_identity(&self) -> Support<ManifestReader<ModuleIdentity, ()>> {
        absent(AbsenceCause::NotYetRead)
    }

    fn project_namespace_membership(
        &self,
    ) -> Support<ManifestReader<ProjectNamespaceMembership, ()>> {
        // standard: RFC 8259 (STD 90), section 2: a JSON text is one value, and the standard names no project manifest.
        absent(AbsenceCause::NoManifests)
    }

    fn file_package(&self) -> Support<ManifestReader<FilePackage, ()>> {
        // standard: RFC 8259 (STD 90), section 2: a JSON text is one value, and the standard names no project manifest.
        absent(AbsenceCause::NoManifests)
    }

    fn analyzed_source(&self) -> Support<ManifestReader<AnalyzedSource, ()>> {
        // standard: RFC 8259 (STD 90), section 2: a JSON text is one value, and the standard names no project manifest.
        absent(AbsenceCause::NoManifests)
    }
}
