//! The `project` use case: implements `ryo_language::project::interface::ProjectUseCase`.
//! HTML defines document trees and no package manifest or dependency graph, so every manifest
//! relation is answered as `AbsenceCause::NoManifests`.

use crate::domain::language::constants::MANIFESTS;
use ryo_language::project::interface::ProjectUseCase;
use ryo_language::{
    AbsenceCause, AnalyzedSource, Bytes, FileId, FilePackage, Files as _, FilesService,
    ManifestDiagnostic, ManifestName, ManifestReader, ModuleIdentity, ObservedEntries,
    PackageDependency, PrimaryFileRole, ProjectContext as _, ProjectContextService, ProjectEntries,
    ProjectError, ProjectNamespaceMembership, ProjectRequest, Resolved, RowWriter,
    SourceDependency, SourcePath, Support, WorkspaceMember, absent,
};

/// `project`, implementing `ryo_language::project::interface::ProjectUseCase`.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct ProjectContract;

impl ProjectContract {
    /// Builds `project`, which calls no port.
    #[must_use = "returns the HTML project contract instance"]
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
        _symbols: &mut ryo_language::Symbols,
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
            observed_entries: ProjectContextService.receipt(&request.observed_entries),
            refused: Vec::new(),
            unlisted: Vec::new(),
            consulted: Vec::new(),
            derived: (),
        })
    }

    fn package_dependency(&self) -> Support<ManifestReader<PackageDependency, ()>> {
        // standard: WHATWG HTML, Parsing HTML documents defines document trees and no package manifest or dependency graph.
        absent(AbsenceCause::NoManifests)
    }

    fn workspace_member(&self) -> Support<ManifestReader<WorkspaceMember, ()>> {
        // standard: WHATWG HTML, Parsing HTML documents defines document trees and no package manifest or dependency graph.
        absent(AbsenceCause::NoManifests)
    }

    fn source_dependency(&self) -> Support<ManifestReader<SourceDependency, ()>> {
        // standard: WHATWG HTML, Parsing HTML documents defines document trees and no package manifest or dependency graph.
        absent(AbsenceCause::NoManifests)
    }

    fn manifest_diagnostic(&self) -> Support<ManifestReader<ManifestDiagnostic, ()>> {
        // standard: WHATWG HTML, Parsing HTML documents defines document trees and no package manifest or dependency graph.
        absent(AbsenceCause::NoManifests)
    }

    fn module_identity(&self) -> Support<ManifestReader<ModuleIdentity, ()>> {
        // standard: WHATWG HTML, Parsing HTML documents defines document trees and no package manifest or dependency graph.
        absent(AbsenceCause::NoManifests)
    }

    fn project_namespace_membership(
        &self,
    ) -> Support<ManifestReader<ProjectNamespaceMembership, ()>> {
        // standard: WHATWG HTML, Parsing HTML documents defines document trees and no package manifest or dependency graph.
        absent(AbsenceCause::NoManifests)
    }

    fn file_package(&self) -> Support<ManifestReader<FilePackage, ()>> {
        // standard: WHATWG HTML, Parsing HTML documents defines document trees and no package manifest or dependency graph.
        absent(AbsenceCause::NoManifests)
    }

    fn analyzed_source(&self) -> Support<ManifestReader<AnalyzedSource, ()>> {
        // standard: WHATWG HTML, Parsing HTML documents defines document trees and no package manifest or dependency graph.
        absent(AbsenceCause::NoManifests)
    }
}
