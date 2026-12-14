//! The `project` use case: implements `ryo_language::project::interface::ProjectUseCase`.
//! HTML defines document trees and no package manifest or dependency graph, so every manifest
//! relation is answered as `AbsenceCause::NoManifests`.

use crate::domain::language::constants::MANIFESTS;
use ryo_language::project::interface::ProjectUseCase;
use ryo_language::{
    AbsenceCause, AnalyzedSource, FilePackage, ManifestDiagnostic, ManifestName, ManifestReader,
    ModuleIdentity, NoPerFileProject, PackageDependency, PrimaryFileRole, ProjectContext as _,
    ProjectContextService, ProjectError, ProjectNamespaceMembership, ProjectRequest, Resolved,
    SourceDependency, SourcePath, Support, WorkspaceMember, absent,
};

/// `project`, implementing `ryo_language::project::interface::ProjectUseCase`.
#[derive(Clone, Copy, Debug)]
pub(super) struct ProjectUseCaseImpl<I, F> {
    /// The instrument kit supplied by the language composition root.
    instruments: I,
    /// Worker-bound manifest classifier.
    files: F,
}

impl<I, F> ProjectUseCaseImpl<I, F> {
    /// Bind the manifest classifier and instruments to the project worker.
    #[must_use = "returns the HTML project contract instance"]
    pub(super) const fn new(instruments: I, files: F) -> Self {
        Self { instruments, files }
    }
}

impl<I: ryo_language::Instruments, F: ryo_language::Files + Send + Sync> ProjectUseCase
    for ProjectUseCaseImpl<I, F>
{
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
                // Preserve the published clock ID across implementation renames.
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
            observed_entries: ProjectContextService.receipt(request.observed_entries),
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
        // standard: WHATWG HTML, Parsing HTML documents defines document trees and no package manifest or dependency graph.
        absent(AbsenceCause::NoManifests)
    }

    fn workspace_member<Worker>(&self) -> Support<ManifestReader<WorkspaceMember, (), Worker>>
    where
        Worker: ryo_language::Instruments,
    {
        // standard: WHATWG HTML, Parsing HTML documents defines document trees and no package manifest or dependency graph.
        absent(AbsenceCause::NoManifests)
    }

    fn source_dependency<Worker>(&self) -> Support<ManifestReader<SourceDependency, (), Worker>>
    where
        Worker: ryo_language::Instruments,
    {
        // standard: WHATWG HTML, Parsing HTML documents defines document trees and no package manifest or dependency graph.
        absent(AbsenceCause::NoManifests)
    }

    fn manifest_diagnostic<Worker>(&self) -> Support<ManifestReader<ManifestDiagnostic, (), Worker>>
    where
        Worker: ryo_language::Instruments,
    {
        // standard: WHATWG HTML, Parsing HTML documents defines document trees and no package manifest or dependency graph.
        absent(AbsenceCause::NoManifests)
    }

    fn module_identity<Worker>(&self) -> Support<ManifestReader<ModuleIdentity, (), Worker>>
    where
        Worker: ryo_language::Instruments,
    {
        // standard: WHATWG HTML, Parsing HTML documents defines document trees and no package manifest or dependency graph.
        absent(AbsenceCause::NoManifests)
    }

    fn project_namespace_membership<Worker>(
        &self,
    ) -> Support<ManifestReader<ProjectNamespaceMembership, (), Worker>>
    where
        Worker: ryo_language::Instruments,
    {
        // standard: WHATWG HTML, Parsing HTML documents defines document trees and no package manifest or dependency graph.
        absent(AbsenceCause::NoManifests)
    }

    fn file_package<Worker>(&self) -> Support<ManifestReader<FilePackage, (), Worker>>
    where
        Worker: ryo_language::Instruments,
    {
        // standard: WHATWG HTML, Parsing HTML documents defines document trees and no package manifest or dependency graph.
        absent(AbsenceCause::NoManifests)
    }

    fn analyzed_source<Worker>(&self) -> Support<ManifestReader<AnalyzedSource, (), Worker>>
    where
        Worker: ryo_language::Instruments,
    {
        // standard: WHATWG HTML, Parsing HTML documents defines document trees and no package manifest or dependency graph.
        absent(AbsenceCause::NoManifests)
    }
}
