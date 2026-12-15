//! The `project` use case: implements `ryo_language::project::interface::ProjectUseCase`. TOML is a format of
//! data with no project of its own: a TOML file is read where it stands, and the manifests written
//! in TOML belong to the language whose tool reads them. It names no manifest, reads nothing, and
//! answers every manifest relation of ryo's catalog as not in the language, for that reason.
use crate::domain::language::constants::MANIFESTS;

use ryo_language::project::interface::ProjectUseCase;
use ryo_language::{
    AbsenceCause, AnalyzedSource, EntryObservation, FilePackage, FilesServicePort, Instruments,
    ManifestDiagnostic, ManifestName, ManifestReader, ModuleIdentity, NoPerFileProject,
    ObservedEntries, PackageDependency, PerFileHandle, PointName, PrimaryFileRole,
    ProjectContextServicePort, ProjectEntrySource, ProjectError, ProjectNamespaceMembership,
    ProjectRequest, Resolved, SourceDependency, SourcePath, Support, WorkspaceMember,
};

/// `project`, implementing `ryo_language::project::interface::ProjectUseCase`.
#[derive(Clone, Copy, Debug)]
pub(super) struct ProjectUseCaseImpl<I, F, C> {
    /// The instrument kit supplied by the language composition root.
    instruments: I,
    /// Worker-bound manifest classifier.
    files: F,
    /// Supplies the observation receipt for each resolution.
    context: C,
}

impl<I, F, C> ProjectUseCaseImpl<I, F, C> {
    /// Bind the classifier, project context and instruments once.
    #[must_use = "constructs the TOML project contract"]
    pub(super) const fn new(instruments: I, files: F, context: C) -> Self {
        Self {
            instruments,
            files,
            context,
        }
    }
}

impl<I, F, C> ProjectUseCase for ProjectUseCaseImpl<I, F, C>
where
    I: Instruments,
    F: FilesServicePort + Send + Sync,
    C: ProjectContextServicePort + Send + Sync,
{
    type Derived = ();
    type PerFile = NoPerFileProject;

    fn per_file(&self) -> PerFileHandle<'_, Self::PerFile> {
        PerFileHandle::Unsupported
    }

    fn manifests(&self) -> &'static [ManifestName] {
        MANIFESTS
    }

    fn primary_role(&self, path: SourcePath<'_>) -> PrimaryFileRole {
        self.instruments.measure(
            PointName::from(concat!(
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

    fn entry_source(&self) -> ProjectEntrySource<'_, Self> {
        ProjectEntrySource::Absent
    }

    fn receipt<'a>(&'a self, observed: &'a ObservedEntries) -> &'a [EntryObservation] {
        self.context.receipt(observed)
    }

    fn resolve(
        &self,
        request: &ProjectRequest<'_>,
    ) -> Result<Resolved<Self::Derived>, ProjectError> {
        Ok(Resolved {
            observed_entries: self.receipt(request.observed_entries).to_vec(),
            refused: Vec::new(),
            unlisted: Vec::new(),
            consulted: Vec::new(),
            derived: (),
        })
    }

    fn package_dependency<Worker>(
        &self,
    ) -> Support<ManifestReader<PackageDependency, Self::Derived, Worker>>
    where
        Worker: Instruments,
    {
        // standard: toml.abnf (TOML 1.1.0), the rule `toml`: a document is expressions of keys, tables and comments, and the standard names no project manifest.
        ryo_language::absent(AbsenceCause::NoManifests)
    }

    fn workspace_member<Worker>(
        &self,
    ) -> Support<ManifestReader<WorkspaceMember, Self::Derived, Worker>>
    where
        Worker: Instruments,
    {
        // standard: toml.abnf (TOML 1.1.0), the rule `toml`: a document is expressions of keys, tables and comments, and the standard names no project manifest.
        ryo_language::absent(AbsenceCause::NoManifests)
    }

    fn source_dependency<Worker>(
        &self,
    ) -> Support<ManifestReader<SourceDependency, Self::Derived, Worker>>
    where
        Worker: Instruments,
    {
        // standard: toml.abnf (TOML 1.1.0), the rule `toml`: a document is expressions of keys, tables and comments, and the standard names no project manifest.
        ryo_language::absent(AbsenceCause::NoManifests)
    }

    fn manifest_diagnostic<Worker>(
        &self,
    ) -> Support<ManifestReader<ManifestDiagnostic, Self::Derived, Worker>>
    where
        Worker: Instruments,
    {
        // standard: toml.abnf (TOML 1.1.0), the rule `toml`: a document is expressions of keys, tables and comments, and the standard names no project manifest.
        ryo_language::absent(AbsenceCause::NoManifests)
    }

    fn module_identity<Worker>(
        &self,
    ) -> Support<ManifestReader<ModuleIdentity, Self::Derived, Worker>>
    where
        Worker: Instruments,
    {
        ryo_language::absent(AbsenceCause::NotYetRead)
    }

    fn project_namespace_membership<Worker>(
        &self,
    ) -> Support<ManifestReader<ProjectNamespaceMembership, Self::Derived, Worker>>
    where
        Worker: Instruments,
    {
        // standard: toml.abnf (TOML 1.1.0), the rule `toml`: a document is expressions of keys, tables and comments, and the standard names no project manifest.
        ryo_language::absent(AbsenceCause::NoManifests)
    }

    fn file_package<Worker>(&self) -> Support<ManifestReader<FilePackage, Self::Derived, Worker>>
    where
        Worker: Instruments,
    {
        // standard: toml.abnf (TOML 1.1.0), the rule `toml`: a document is expressions of keys, tables and comments, and the standard names no project manifest.
        ryo_language::absent(AbsenceCause::NoManifests)
    }

    fn analyzed_source<Worker>(
        &self,
    ) -> Support<ManifestReader<AnalyzedSource, Self::Derived, Worker>>
    where
        Worker: Instruments,
    {
        // standard: toml.abnf (TOML 1.1.0), the rule `toml`: a document is expressions of keys, tables and comments, and the standard names no project manifest.
        ryo_language::absent(AbsenceCause::NoManifests)
    }
}
