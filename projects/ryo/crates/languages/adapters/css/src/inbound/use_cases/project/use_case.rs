//! The `project` use case: implements `ryo_language::project::interface::ProjectUseCase`. CSS has no manifest of its own: a stylesheet is read
//! where it stands, and what it imports is a `static_import` of its tree. It names no manifest, reads nothing, and answers every
//! manifest relation of ryo's catalog as not in the language, for that reason.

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
    /// `project`, which calls no port.
    #[must_use = "discarding the constructed project contract drops the reader"]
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

    fn project_entries(&self, _request: &ProjectRequest, _entries: &mut ProjectEntries) {}

    fn resolve(&self, request: &ProjectRequest) -> Result<Resolved, ProjectError> {
        Ok(Resolved {
            observed_entries: request.observed_entries.as_slice().to_vec(),
            refused: Vec::new(),
            unlisted: Vec::new(),
            consulted: Vec::new(),
            derived: (),
        })
    }

    fn package_dependency(&self) -> Support<ManifestReader<PackageDependency>> {
        // standard: the CSS Syntax Module Level 3, §3 Tokenizing and Parsing CSS: a stylesheet is parsed from its text alone and the standard defines no manifest; it names no package, so no dependency of one.
        absent(AbsenceCause::NoManifests)
    }

    fn workspace_member(&self) -> Support<ManifestReader<WorkspaceMember>> {
        // standard: the CSS Syntax Module Level 3, §3 Tokenizing and Parsing CSS: a stylesheet is parsed from its text alone and the standard defines no manifest; it has no workspace of packages, so no member of one.
        absent(AbsenceCause::NoManifests)
    }

    fn source_dependency(&self) -> Support<ManifestReader<SourceDependency>> {
        // standard: the CSS Syntax Module Level 3, §3 Tokenizing and Parsing CSS: a stylesheet is parsed from its text alone and the standard defines no manifest; it names no package manager, so no dependency on a source of one.
        absent(AbsenceCause::NoManifests)
    }

    fn manifest_diagnostic(&self) -> Support<ManifestReader<ManifestDiagnostic>> {
        // standard: the CSS Syntax Module Level 3, §3 Tokenizing and Parsing CSS: a stylesheet is parsed from its text alone and the standard defines no manifest.
        absent(AbsenceCause::NoManifests)
    }

    fn module_identity(&self) -> Support<ManifestReader<ModuleIdentity>> {
        // standard: the CSS Syntax Module Level 3, §3 Tokenizing and Parsing CSS: a stylesheet is parsed from its text alone and the standard defines no manifest.
        absent(AbsenceCause::NoManifests)
    }

    fn project_namespace_membership(&self) -> Support<ManifestReader<ProjectNamespaceMembership>> {
        // standard: the CSS Syntax Module Level 3, §3 Tokenizing and Parsing CSS: a stylesheet is parsed from its text alone and the standard defines no manifest.
        absent(AbsenceCause::NoManifests)
    }

    fn file_package(&self) -> Support<ManifestReader<FilePackage>> {
        // standard: the CSS Syntax Module Level 3, §3 Tokenizing and Parsing CSS: a stylesheet is parsed from its text alone and the standard defines no manifest; it has no package a file belongs to.
        absent(AbsenceCause::NoManifests)
    }

    fn analyzed_source(&self) -> Support<ManifestReader<AnalyzedSource>> {
        // standard: the CSS Syntax Module Level 3, §3 Tokenizing and Parsing CSS: a stylesheet is parsed from its text alone and the standard defines no manifest; it has no manifest that lists the sources of a package.
        absent(AbsenceCause::NoManifests)
    }
}
