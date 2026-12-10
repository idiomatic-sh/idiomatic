//! The `project` use case: implements `ryo_language::project::interface::ProjectUseCase`. TOML is a format of
//! data with no project of its own: a TOML file is read where it stands, and the manifests written
//! in TOML belong to the language whose tool reads them. It names no manifest, reads nothing, and
//! answers every manifest relation of ryo's catalog as not in the language, for that reason.

use crate::domain::language::constants::MANIFESTS;
use ryo_language::project::interface::ProjectUseCase;
use ryo_language::{
    AbsenceCause, AnalyzedSource, Bytes, FileId, FilePackage, Files as _, FilesService,
    ManifestDiagnostic, ManifestName, ManifestReader, ModuleIdentity, ObservedEntries,
    PackageDependency, PrimaryFileRole, ProjectContext as _, ProjectContextService, ProjectEntries,
    ProjectError, ProjectNamespaceMembership, ProjectRequest, Resolved, RowWriter,
    SourceDependency, SourcePath, Support, Symbols, WorkspaceMember, absent,
};

/// `project`, implementing `ryo_language::project::interface::ProjectUseCase`.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct ProjectContract;

impl ProjectContract {
    /// Builds the TOML project use case, which calls no port.
    #[must_use = "constructs the TOML project contract"]
    pub(crate) fn new() -> Self {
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

    fn resolve(&self, request: &ProjectRequest) -> Result<Resolved<Self::Derived>, ProjectError> {
        Ok(Resolved {
            observed_entries: ProjectContextService.receipt(&request.observed_entries),
            refused: Vec::new(),
            unlisted: Vec::new(),
            consulted: Vec::new(),
            derived: (),
        })
    }

    fn package_dependency(&self) -> Support<ManifestReader<PackageDependency, Self::Derived>> {
        // standard: toml.abnf (TOML 1.1.0), the rule `toml`: a document is expressions of keys, tables and comments, and the standard names no project manifest.
        absent(AbsenceCause::NoManifests)
    }

    fn workspace_member(&self) -> Support<ManifestReader<WorkspaceMember, Self::Derived>> {
        // standard: toml.abnf (TOML 1.1.0), the rule `toml`: a document is expressions of keys, tables and comments, and the standard names no project manifest.
        absent(AbsenceCause::NoManifests)
    }

    fn source_dependency(&self) -> Support<ManifestReader<SourceDependency, Self::Derived>> {
        // standard: toml.abnf (TOML 1.1.0), the rule `toml`: a document is expressions of keys, tables and comments, and the standard names no project manifest.
        absent(AbsenceCause::NoManifests)
    }

    fn manifest_diagnostic(&self) -> Support<ManifestReader<ManifestDiagnostic, Self::Derived>> {
        // standard: toml.abnf (TOML 1.1.0), the rule `toml`: a document is expressions of keys, tables and comments, and the standard names no project manifest.
        absent(AbsenceCause::NoManifests)
    }

    fn module_identity(&self) -> Support<ManifestReader<ModuleIdentity, Self::Derived>> {
        absent(AbsenceCause::NotYetRead)
    }

    fn project_namespace_membership(
        &self,
    ) -> Support<ManifestReader<ProjectNamespaceMembership, Self::Derived>> {
        // standard: toml.abnf (TOML 1.1.0), the rule `toml`: a document is expressions of keys, tables and comments, and the standard names no project manifest.
        absent(AbsenceCause::NoManifests)
    }

    fn file_package(&self) -> Support<ManifestReader<FilePackage, Self::Derived>> {
        // standard: toml.abnf (TOML 1.1.0), the rule `toml`: a document is expressions of keys, tables and comments, and the standard names no project manifest.
        absent(AbsenceCause::NoManifests)
    }

    fn analyzed_source(&self) -> Support<ManifestReader<AnalyzedSource, Self::Derived>> {
        // standard: toml.abnf (TOML 1.1.0), the rule `toml`: a document is expressions of keys, tables and comments, and the standard names no project manifest.
        absent(AbsenceCause::NoManifests)
    }
}
