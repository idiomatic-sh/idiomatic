//! The `project` use case: implements `ryo_language::project::interface::ProjectUseCase`.
//! Markdown is a format of documents with no project of its own: a Markdown file is read where it
//! stands. It names no manifest, reads nothing, and answers every manifest relation of ryo's
//! catalog as absent, citing mdast and micromark.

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
    /// Computes the receipt for observed entries.
    context: C,
}

impl<I, F: Files, C: ProjectContext> ProjectContract<I, F, C> {
    /// Bind file classification at the provider root.
    #[must_use = "returns the Markdown ProjectUseCase implementation"]
    pub(crate) const fn new(instruments: I, files: F, context: C) -> Self {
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

    fn resolve(&self, request: &ProjectRequest<'_>) -> Result<Resolved<()>, ProjectError> {
        let receipt = self.context.receipt(request.observed_entries);
        Ok(Resolved {
            observed_entries: receipt,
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
        // standard: mdast.md and micromark-util-types.d.ts: neither defines a project manifest; a Markdown file is a document, not a package.
        Support::absent(AbsenceCause::NoManifests)
    }

    fn workspace_member<Worker>(&self) -> Support<ManifestReader<WorkspaceMember, (), Worker>>
    where
        Worker: ryo_language::Instruments,
    {
        // standard: mdast.md and micromark-util-types.d.ts: neither defines a project manifest; a Markdown file is a document, not a package.
        Support::absent(AbsenceCause::NoManifests)
    }

    fn source_dependency<Worker>(&self) -> Support<ManifestReader<SourceDependency, (), Worker>>
    where
        Worker: ryo_language::Instruments,
    {
        // standard: mdast.md and micromark-util-types.d.ts: neither defines a project manifest; a Markdown file is a document, not a package.
        Support::absent(AbsenceCause::NoManifests)
    }

    fn manifest_diagnostic<Worker>(&self) -> Support<ManifestReader<ManifestDiagnostic, (), Worker>>
    where
        Worker: ryo_language::Instruments,
    {
        // standard: mdast.md and micromark-util-types.d.ts: neither defines a project manifest; a Markdown file is a document, not a package.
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
        // standard: mdast.md and micromark-util-types.d.ts: neither defines a project manifest; a Markdown file is a document, not a package.
        Support::absent(AbsenceCause::NoManifests)
    }

    fn file_package<Worker>(&self) -> Support<ManifestReader<FilePackage, (), Worker>>
    where
        Worker: ryo_language::Instruments,
    {
        // standard: mdast.md and micromark-util-types.d.ts: neither defines a project manifest; a Markdown file is a document, not a package.
        Support::absent(AbsenceCause::NoManifests)
    }

    fn analyzed_source<Worker>(&self) -> Support<ManifestReader<AnalyzedSource, (), Worker>>
    where
        Worker: ryo_language::Instruments,
    {
        // standard: mdast.md and micromark-util-types.d.ts: neither defines a project manifest; a Markdown file is a document, not a package.
        Support::absent(AbsenceCause::NoManifests)
    }
}
