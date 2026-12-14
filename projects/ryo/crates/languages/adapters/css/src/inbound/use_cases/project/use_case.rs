//! The `project` use case: implements `ryo_language::project::interface::ProjectUseCase`. CSS has no manifest of its own: a stylesheet is read
//! where it stands, and what it imports is a `static_import` of its tree. It names no manifest, reads nothing, and answers every
//! manifest relation of ryo's catalog as not in the language, for that reason.

use crate::domain::language::constants::MANIFESTS;
use ryo_language::project::interface::ProjectUseCase;
use ryo_language::{
    AbsenceCause, AnalyzedSource, FilePackage, ManifestDiagnostic, ManifestName, ManifestReader,
    ModuleIdentity, NoPerFileProject, PackageDependency, PrimaryFileRole, ProjectError,
    ProjectNamespaceMembership, ProjectRequest, Resolved, SourceDependency, SourcePath, Support,
    WorkspaceMember, absent,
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
    #[must_use = "discarding the constructed project contract drops the reader"]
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
    I: ryo_language::Instruments,
    F: ryo_language::FilesServicePort + Send + Sync,
    C: ryo_language::ProjectContextServicePort + Send + Sync,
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

    fn receipt<'a>(
        &'a self,
        observed: &'a ryo_language::ObservedEntries,
    ) -> &'a [ryo_language::EntryObservation] {
        self.context.receipt(observed)
    }

    fn resolve(&self, request: &ProjectRequest<'_>) -> Result<Resolved, ProjectError> {
        Ok(Resolved {
            observed_entries: self.receipt(request.observed_entries).to_vec(),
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
        // standard: the CSS Syntax Module Level 3, §3 Tokenizing and Parsing CSS: a stylesheet is parsed from its text alone and the standard defines no manifest; it names no package, so no dependency of one.
        absent(AbsenceCause::NoManifests)
    }

    fn workspace_member<Worker>(&self) -> Support<ManifestReader<WorkspaceMember, (), Worker>>
    where
        Worker: ryo_language::Instruments,
    {
        // standard: the CSS Syntax Module Level 3, §3 Tokenizing and Parsing CSS: a stylesheet is parsed from its text alone and the standard defines no manifest; it has no workspace of packages, so no member of one.
        absent(AbsenceCause::NoManifests)
    }

    fn source_dependency<Worker>(&self) -> Support<ManifestReader<SourceDependency, (), Worker>>
    where
        Worker: ryo_language::Instruments,
    {
        // standard: the CSS Syntax Module Level 3, §3 Tokenizing and Parsing CSS: a stylesheet is parsed from its text alone and the standard defines no manifest; it names no package manager, so no dependency on a source of one.
        absent(AbsenceCause::NoManifests)
    }

    fn manifest_diagnostic<Worker>(&self) -> Support<ManifestReader<ManifestDiagnostic, (), Worker>>
    where
        Worker: ryo_language::Instruments,
    {
        // standard: the CSS Syntax Module Level 3, §3 Tokenizing and Parsing CSS: a stylesheet is parsed from its text alone and the standard defines no manifest.
        absent(AbsenceCause::NoManifests)
    }

    fn module_identity<Worker>(&self) -> Support<ManifestReader<ModuleIdentity, (), Worker>>
    where
        Worker: ryo_language::Instruments,
    {
        // standard: the CSS Syntax Module Level 3, §3 Tokenizing and Parsing CSS: a stylesheet is parsed from its text alone and the standard defines no manifest.
        absent(AbsenceCause::NoManifests)
    }

    fn project_namespace_membership<Worker>(
        &self,
    ) -> Support<ManifestReader<ProjectNamespaceMembership, (), Worker>>
    where
        Worker: ryo_language::Instruments,
    {
        // standard: the CSS Syntax Module Level 3, §3 Tokenizing and Parsing CSS: a stylesheet is parsed from its text alone and the standard defines no manifest.
        absent(AbsenceCause::NoManifests)
    }

    fn file_package<Worker>(&self) -> Support<ManifestReader<FilePackage, (), Worker>>
    where
        Worker: ryo_language::Instruments,
    {
        // standard: the CSS Syntax Module Level 3, §3 Tokenizing and Parsing CSS: a stylesheet is parsed from its text alone and the standard defines no manifest; it has no package a file belongs to.
        absent(AbsenceCause::NoManifests)
    }

    fn analyzed_source<Worker>(&self) -> Support<ManifestReader<AnalyzedSource, (), Worker>>
    where
        Worker: ryo_language::Instruments,
    {
        // standard: the CSS Syntax Module Level 3, §3 Tokenizing and Parsing CSS: a stylesheet is parsed from its text alone and the standard defines no manifest; it has no manifest that lists the sources of a package.
        absent(AbsenceCause::NoManifests)
    }
}
