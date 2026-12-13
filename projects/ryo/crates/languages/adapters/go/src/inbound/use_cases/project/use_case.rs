//! The `project` use case: implements `ryo_language::project::interface::ProjectUseCase`. It says
//! which files are the manifests it reads (`go.mod`, `go.work`), asks the manifest reading port what
//! each declares, and answers every manifest relation of ryo's catalog for Go.

use crate::domain::fact_notes::types::Note;
use crate::domain::links::interface::Links;
use crate::domain::links::types::Linked;
use crate::domain::manifests::collections::manifests::analyzed_source::item::AnalyzedSourceItem;
use crate::domain::manifests::collections::manifests::file_package::item::FilePackageItem;
use crate::domain::manifests::collections::manifests::manifest_diagnostic::item::ManifestDiagnosticItem;
use crate::domain::manifests::collections::manifests::package_dependency::item::PackageDependencyItem;
use crate::domain::manifests::collections::manifests::source_dependency::item::SourceDependencyItem;
use crate::domain::manifests::collections::manifests::workspace_member::item::WorkspaceMemberItem;
use crate::domain::manifests::interface::{LinksDemand, Manifests};
use crate::domain::manifests::types::{ProjectData, ProjectName};
use crate::domain::modules::interface::Modules;
use crate::domain::modules::types::{
    GoModules, Manifest, ManifestPath, ManifestRefusal, Manifestness, Reason as Said,
};
use crate::outbound::manifest_reading::interface::ManifestReadingPort;
use crate::outbound::notes::errors::NotesError;
use crate::outbound::notes::interface::NotesPort;
use ryo_language::project::interface::ProjectUseCase;
use ryo_language::{
    AbsenceCause, AnalyzedSource, FilePackage, FilePath, Files, ManifestDiagnostic, ManifestName,
    ManifestReader, ModuleIdentity, NoPerFileProject, PackageDependency, PrimaryFileRole,
    ProjectContext, ProjectError, ProjectNamespaceMembership, ProjectRequest, Refused, Resolved,
    SourceDependency, SourcePath, Support, ToolMessage, WorkspaceMember, absent, reads_manifests,
};

/// Environment trait bundling Go's outbound ports for `ProjectContract`.
pub(crate) trait ProjectPorts: Send + Sync {
    /// The file classifier shared by this project.
    type Files: Files + Send + Sync;
    /// Read the selected file classifier.
    fn files(&self) -> &Self::Files;
    /// Manifest reading adapter (`gomod`).
    type Manifest: ManifestReadingPort;
    /// Per-file note codec (`postcard`).
    type Notes: NotesPort;

    /// Borrows the manifest reader.
    fn manifest(&self) -> &Self::Manifest;
    /// Borrows the note codec.
    fn notes(&self) -> &Self::Notes;
}

/// `project`, implementing `ryo_language::project::interface::ProjectUseCase`.
pub(crate) struct ProjectContract<P, I, D, L, M, C> {
    /// Source link demand and declared project basenames.
    manifests: D,
    /// Project link resolution over decoded notes.
    links: L,
    /// Project dictionary writer.
    named: ProjectName,
    /// Identify module and workspace paths.
    modules: M,
    /// Preserve the ordered receipt for observed entries.
    context: C,
    /// The instrument kit supplied by the language composition root.
    instruments: I,
    /// Injected collaborators for manifest reading and per-file notes decoding.
    ports: P,
}

impl<P, I, D, L, M, C> ProjectContract<P, I, D, L, M, C>
where
    P: ProjectPorts,
    I: ryo_language::Instruments,
    D: Manifests + Send + Sync,
    L: Links<Model = Linked> + Send + Sync,
    M: Modules<Workspace = GoModules> + Send + Sync,
    C: ProjectContext + Send + Sync,
{
    /// Builds `ProjectContract` over the injected `ports`.
    #[must_use = "returns the constructed Go ProjectContract"]
    pub(crate) const fn new(
        instruments: I,
        manifests: D,
        links: L,
        modules: M,
        named: ProjectName,
        context: C,
        ports: P,
    ) -> Self {
        Self {
            manifests,
            links,
            named,
            modules,
            context,
            instruments,
            ports,
        }
    }

    /// The notes the parse left of each file of the request, in the order of its files: none for a file it left none of, or whose
    /// bytes are no note.
    fn notes_of(&self, request: &ProjectRequest<'_>) -> Vec<Option<Note>> {
        let mut notes = Vec::with_capacity(request.notes.len());
        for &bytes in request.notes {
            let raw: &[u8] = bytes.into();
            if raw.is_empty() {
                notes.push(None);
                continue;
            }
            match self.ports.notes().note_in(bytes) {
                Ok(note) => notes.push(Some(note)),
                Err(NotesError::NotANote) => notes.push(None),
            }
        }
        notes
    }

    /// What the manifests of the request declare: the modules and workspaces, and the manifests the tool refused.
    fn modules(&self, request: &ProjectRequest<'_>) -> GoModules {
        let mut found = Vec::new();
        let mut refused = Vec::new();
        for manifest in request.manifests {
            let kind = self.modules.manifestness_of(&manifest.path);
            if kind == Manifestness::Other {
                continue;
            }
            let manifest_path: Box<str> = manifest.path.as_ref().into();
            match self.ports.manifest().declared(kind, &manifest.text) {
                Ok(declared) => found.push(Manifest {
                    manifest: ManifestPath(manifest_path),
                    declared,
                }),
                Err(error) => refused.push(ManifestRefusal {
                    manifest: ManifestPath(manifest_path),
                    reason: Said(error.to_string().into()),
                }),
            }
        }
        self.modules.assemble(found, refused)
    }
}

impl<P, I, D, L, M, C> ProjectUseCase for ProjectContract<P, I, D, L, M, C>
where
    P: ProjectPorts,
    I: ryo_language::Instruments,
    D: Manifests + Send + Sync,
    L: Links<Model = Linked> + Send + Sync,
    M: Modules<Workspace = GoModules> + Send + Sync,
    C: ProjectContext + Send + Sync,
{
    type Derived = ProjectData;
    type PerFile = NoPerFileProject;

    fn per_file(&self) -> ryo_language::PerFileHandle<'_, Self::PerFile> {
        ryo_language::PerFileHandle::Unsupported
    }

    fn manifests(&self) -> &'static [ManifestName] {
        self.manifests.names()
    }

    fn primary_role(&self, path: SourcePath<'_>) -> PrimaryFileRole {
        self.instruments.measure(
            ryo_language::PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(ProjectContract.primary_role)
            )),
            || {
                self.ports
                    .files()
                    .primary_role_from_manifests(path, self.manifests().iter().copied())
            },
        )
    }

    fn entry_source(&self) -> ryo_language::ProjectEntrySource<'_, Self> {
        ryo_language::ProjectEntrySource::Absent
    }

    fn resolve(&self, request: &ProjectRequest<'_>) -> Result<Resolved<ProjectData>, ProjectError> {
        let modules = self.modules(request);
        let refused = modules
            .refused
            .iter()
            .map(|each| Refused {
                path: FilePath::from(each.manifest.0.as_ref().to_owned()),
                reason: ToolMessage::from(each.reason.0.as_ref().to_owned()),
            })
            .collect();
        let derived = if self.manifests.links_demand(request.wanted) == LinksDemand::Needed {
            self.links
                .linked(request.files, &self.notes_of(request), modules)
        } else {
            Linked {
                modules,
                ..Linked::default()
            }
        };
        Ok(Resolved {
            observed_entries: self.context.receipt(request.observed_entries),
            refused,
            unlisted: Vec::new(),
            consulted: Vec::new(),
            derived: ProjectData {
                linked: derived,
                named: self.named,
            },
        })
    }

    fn package_dependency<Worker>(
        &self,
    ) -> Support<ManifestReader<PackageDependency, ProjectData, Worker>>
    where
        Worker: ryo_language::Instruments,
    {
        reads_manifests::<<GoManifests as ryo_language::ManifestPlan<Self>>::PackageDependency, _>()
    }

    fn workspace_member<Worker>(
        &self,
    ) -> Support<ManifestReader<WorkspaceMember, ProjectData, Worker>>
    where
        Worker: ryo_language::Instruments,
    {
        reads_manifests::<<GoManifests as ryo_language::ManifestPlan<Self>>::WorkspaceMember, _>()
    }

    fn source_dependency<Worker>(
        &self,
    ) -> Support<ManifestReader<SourceDependency, ProjectData, Worker>>
    where
        Worker: ryo_language::Instruments,
    {
        reads_manifests::<<GoManifests as ryo_language::ManifestPlan<Self>>::SourceDependency, _>()
    }

    fn manifest_diagnostic<Worker>(
        &self,
    ) -> Support<ManifestReader<ManifestDiagnostic, ProjectData, Worker>>
    where
        Worker: ryo_language::Instruments,
    {
        reads_manifests::<<GoManifests as ryo_language::ManifestPlan<Self>>::ManifestDiagnostic, _>(
        )
    }

    fn module_identity<Worker>(
        &self,
    ) -> Support<ManifestReader<ModuleIdentity, ProjectData, Worker>>
    where
        Worker: ryo_language::Instruments,
    {
        absent(AbsenceCause::NotYetRead)
    }

    fn project_namespace_membership<Worker>(
        &self,
    ) -> Support<ManifestReader<ProjectNamespaceMembership, ProjectData, Worker>>
    where
        Worker: ryo_language::Instruments,
    {
        absent(AbsenceCause::NotYetRead)
    }

    fn file_package<Worker>(&self) -> Support<ManifestReader<FilePackage, ProjectData, Worker>>
    where
        Worker: ryo_language::Instruments,
    {
        reads_manifests::<<GoManifests as ryo_language::ManifestPlan<Self>>::FilePackage, _>()
    }

    fn analyzed_source<Worker>(
        &self,
    ) -> Support<ManifestReader<AnalyzedSource, ProjectData, Worker>>
    where
        Worker: ryo_language::Instruments,
    {
        reads_manifests::<<GoManifests as ryo_language::ManifestPlan<Self>>::AnalyzedSource, _>()
    }
}

/// Compile each manifest dispatch against the Go project model.
pub(crate) struct GoManifests;

impl<P, I, D, L, M, C> ryo_language::ManifestPlan<ProjectContract<P, I, D, L, M, C>> for GoManifests
where
    P: ProjectPorts,
    I: ryo_language::Instruments,
    D: Manifests + Send + Sync,
    L: Links<Model = Linked> + Send + Sync,
    M: Modules<Workspace = GoModules> + Send + Sync,
    C: ProjectContext + Send + Sync,
{
    type AnalyzedSource = AnalyzedSourceItem;
    type FilePackage = FilePackageItem;
    type ManifestDiagnostic = ManifestDiagnosticItem;
    type ModuleIdentity = ryo_language::RegisteredManifest;
    type PackageDependency = PackageDependencyItem;
    type ProjectNamespaceMembership = ryo_language::RegisteredManifest;
    type SourceDependency = SourceDependencyItem;
    type WorkspaceMember = WorkspaceMemberItem;
}
