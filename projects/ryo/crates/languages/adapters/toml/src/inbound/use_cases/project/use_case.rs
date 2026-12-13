//! The `project` use case: implements `ryo_language::project::interface::ProjectUseCase`. TOML is a format of
//! data with no project of its own: a TOML file is read where it stands, and the manifests written
//! in TOML belong to the language whose tool reads them. It names no manifest, reads nothing, and
//! answers every manifest relation of ryo's catalog as not in the language, for that reason.

use crate::domain::language::constants::MANIFESTS;
use ryo_language::project::interface::ProjectUseCase;
use ryo_language::{
    AbsenceCause, AnalyzedSource, FilePackage, Files, ManifestDiagnostic, ManifestName,
    ManifestReader, ModuleIdentity, NoPerFileProject, PackageDependency, PrimaryFileRole,
    ProjectContext, ProjectError, ProjectNamespaceMembership, ProjectRequest, Resolved,
    SourceDependency, SourcePath, Support, WorkspaceMember,
};

/// `project`, implementing `ryo_language::project::interface::ProjectUseCase`.
#[derive(Clone, Debug)]
pub(crate) struct ProjectContract<I, F, C> {
    /// The instrument kit supplied by the language composition root.
    instruments: I,
    /// File role policy selected by the provider.
    files: F,
    /// Creates the ordered receipt of observed entries.
    context: C,
}

impl<I: ryo_language::Instruments, F: Files, C: ProjectContext> ProjectContract<I, F, C> {
    /// Bind file classification and observation handling at the provider root.
    #[must_use = "constructs the TOML project contract"]
    pub(crate) fn new(instruments: I, files: F, context: C) -> Self {
        Self {
            instruments,
            files,
            context,
        }
    }
}

impl<
    I: ryo_language::Instruments,
    F: Files + Send + Sync + 'static,
    C: ProjectContext + Send + Sync + 'static,
> ProjectUseCase for ProjectContract<I, F, C>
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

    fn resolve(
        &self,
        request: &ProjectRequest<'_>,
    ) -> Result<Resolved<Self::Derived>, ProjectError> {
        Ok(Resolved {
            observed_entries: self.context.receipt(request.observed_entries),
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
        Worker: ryo_language::Instruments,
    {
        // standard: toml.abnf (TOML 1.1.0), the rule `toml`: a document is expressions of keys, tables and comments, and the standard names no project manifest.
        Support::absent(AbsenceCause::NoManifests)
    }

    fn workspace_member<Worker>(
        &self,
    ) -> Support<ManifestReader<WorkspaceMember, Self::Derived, Worker>>
    where
        Worker: ryo_language::Instruments,
    {
        // standard: toml.abnf (TOML 1.1.0), the rule `toml`: a document is expressions of keys, tables and comments, and the standard names no project manifest.
        Support::absent(AbsenceCause::NoManifests)
    }

    fn source_dependency<Worker>(
        &self,
    ) -> Support<ManifestReader<SourceDependency, Self::Derived, Worker>>
    where
        Worker: ryo_language::Instruments,
    {
        // standard: toml.abnf (TOML 1.1.0), the rule `toml`: a document is expressions of keys, tables and comments, and the standard names no project manifest.
        Support::absent(AbsenceCause::NoManifests)
    }

    fn manifest_diagnostic<Worker>(
        &self,
    ) -> Support<ManifestReader<ManifestDiagnostic, Self::Derived, Worker>>
    where
        Worker: ryo_language::Instruments,
    {
        // standard: toml.abnf (TOML 1.1.0), the rule `toml`: a document is expressions of keys, tables and comments, and the standard names no project manifest.
        Support::absent(AbsenceCause::NoManifests)
    }

    fn module_identity<Worker>(
        &self,
    ) -> Support<ManifestReader<ModuleIdentity, Self::Derived, Worker>>
    where
        Worker: ryo_language::Instruments,
    {
        Support::absent(AbsenceCause::NotYetRead)
    }

    fn project_namespace_membership<Worker>(
        &self,
    ) -> Support<ManifestReader<ProjectNamespaceMembership, Self::Derived, Worker>>
    where
        Worker: ryo_language::Instruments,
    {
        // standard: toml.abnf (TOML 1.1.0), the rule `toml`: a document is expressions of keys, tables and comments, and the standard names no project manifest.
        Support::absent(AbsenceCause::NoManifests)
    }

    fn file_package<Worker>(&self) -> Support<ManifestReader<FilePackage, Self::Derived, Worker>>
    where
        Worker: ryo_language::Instruments,
    {
        // standard: toml.abnf (TOML 1.1.0), the rule `toml`: a document is expressions of keys, tables and comments, and the standard names no project manifest.
        Support::absent(AbsenceCause::NoManifests)
    }

    fn analyzed_source<Worker>(
        &self,
    ) -> Support<ManifestReader<AnalyzedSource, Self::Derived, Worker>>
    where
        Worker: ryo_language::Instruments,
    {
        // standard: toml.abnf (TOML 1.1.0), the rule `toml`: a document is expressions of keys, tables and comments, and the standard names no project manifest.
        Support::absent(AbsenceCause::NoManifests)
    }
}
