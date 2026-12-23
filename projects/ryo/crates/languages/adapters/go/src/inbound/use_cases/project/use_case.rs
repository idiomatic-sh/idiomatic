//! The `project` use case: implements `ryo_language::project::interface::ProviderServicePort`. It says
//! which files are the manifests it reads (`go.mod`, `go.work`), asks the manifest reading port what
//! each declares, and answers every manifest relation of ryo's catalog for Go.

use crate::domain::links::interface::LinksServicePort;
use crate::domain::links::types::{GoFileNote, Linked};
use crate::domain::manifests::collections::manifests::analyzed_source::item::AnalyzedSourceItem;
use crate::domain::manifests::collections::manifests::file_package::item::FilePackageItem;
use crate::domain::manifests::collections::manifests::manifest_diagnostic::item::ManifestDiagnosticItem;
use crate::domain::manifests::collections::manifests::package_dependency::item::PackageDependencyItem;
use crate::domain::manifests::collections::manifests::source_dependency::item::SourceDependencyItem;
use crate::domain::manifests::collections::manifests::workspace_member::item::WorkspaceMemberItem;
use crate::domain::manifests::interface::{LinksDemand, ManifestsServicePort};
use crate::domain::modules::interface::ModulesServicePort;
use crate::domain::modules::types::{
    GoModules, Manifest, ManifestList, ManifestPath, ManifestRefusal, ManifestRefusals,
    Manifestness, Reason as Said,
};
use crate::outbound::manifest_reading::interface::ManifestReadingOutboundPort;
use crate::outbound::notes::errors::NotesError;
use crate::outbound::notes::interface::NotesOutboundPort;
use crate::types::GoManifests;
use core::marker::PhantomData;
use ryo_language::AbsenceCause;
use ryo_language::AnalyzedSource;
use ryo_language::CatalogMembership;
use ryo_language::FilePackage;
use ryo_language::Instruments;
use ryo_language::ManifestDiagnostic;
use ryo_language::ModuleIdentity;
use ryo_language::PackageDependency;
use ryo_language::PointName;
use ryo_language::ProjectNamespaceMembership;
use ryo_language::RelationsItem;
use ryo_language::RowsServicePort as Rows;
use ryo_language::SourceDependency;
use ryo_language::WorkspaceMember;
use ryo_language::author::concepts::files::interface::FilesServicePort;
use ryo_language::author::concepts::project_context::interface::ProjectContextServicePort;
use ryo_language::author::types::EntryObservation;
use ryo_language::author::types::FilePath;
use ryo_language::author::types::ManifestName;
use ryo_language::author::types::ObservedEntries;
use ryo_language::author::types::PrimaryFileRole;
use ryo_language::author::types::ProjectDependencies;
use ryo_language::author::types::SourcePath;
use ryo_language::author::types::ToolMessage;
use ryo_language::connection::concepts::manifest::interface::ManifestReader;
use ryo_language::connection::concepts::manifest::interface::ManifestServicePort;
use ryo_language::connection::concepts::manifest::types::ManifestSelection;
use ryo_language::connection::concepts::manifest::types::ProjectRequest;
use ryo_language::connection::concepts::manifest::types::Refused;
use ryo_language::connection::concepts::manifest::types::Resolved;
use ryo_language::connection::concepts::manifest::types::Support;
use ryo_language::connection::concepts::manifest_item::interface::ManifestRoute;
use ryo_language::connection::concepts::project_rows::types::ProjectFileRows;
use ryo_language::connection::errors::ProjectError;
use ryo_language::project::concepts::linked::interface::ManifestPlan;
use ryo_language::project::concepts::project_entry::interface::ProjectEntrySource;
use ryo_language::project::concepts::provider::interface::PerFileHandle;
use ryo_language::project::concepts::provider::interface::ProviderServicePort;
use ryo_language::project::concepts::provider::types::NoPerFileReader as NoPerFileProject;
/// `project`, implementing `ryo_language::project::interface::ProviderServicePort`.
#[derive(Debug)]
pub(super) struct ProjectUseCaseImpl<D, M, N, I, F, C, L, A> {
    /// Source link demand and declared project basenames.
    manifests: D,
    /// Project link resolution over decoded notes.
    links: L,
    /// Assembly of ordered manifest lists.
    assembler: A,
    /// The instrument kit supplied by the language composition root.
    instruments: I,
    /// Parser for Go manifests.
    manifest: M,
    /// Codec for per-file notes.
    notes: N,
    /// Worker-bound manifest classifier.
    files: F,
    /// Supplies the observation receipt for each resolution.
    context: C,
}

impl<D, M, N, I: Instruments, F, C, L: LinksServicePort, A: ModulesServicePort>
    ProjectUseCaseImpl<D, M, N, I, F, C, L, A>
where
    D: ManifestsServicePort + Send + Sync,
    M: ManifestReadingOutboundPort,
    N: NotesOutboundPort,
    F: FilesServicePort + Send + Sync,
    C: ProjectContextServicePort + Send + Sync,
{
    /// Builds `ProjectUseCaseImpl` over the injected ports.
    #[must_use = "returns the constructed Go ProjectUseCaseImpl"]
    pub(super) fn new(
        instruments: I,
        dependencies: ProjectDependencies<F, C>,
        manifests: D,
        links: L,
        assembler: A,
        manifest: M,
        notes: N,
    ) -> Self {
        Self {
            manifests,
            links,
            assembler,
            instruments,
            manifest,
            notes,
            files: dependencies.files,
            context: dependencies.context,
        }
    }

    /// The notes the parse left of each file of the request, in the order of its files: none for a file it left none of, or whose
    /// bytes are no note.
    fn notes_of(&self, request: &ProjectRequest<'_>) -> Vec<GoFileNote> {
        let mut notes = Vec::with_capacity(request.notes.len());
        for &bytes in request.notes {
            let raw: &[u8] = bytes.into();
            if raw.is_empty() {
                notes.push(GoFileNote::Absent);
                continue;
            }
            match self.notes.note_in(bytes) {
                Ok(note) => notes.push(GoFileNote::Present(note)),
                Err(NotesError::NotANote) => notes.push(GoFileNote::Absent),
            }
        }
        notes
    }

    /// What the manifests of the request declare: the modules and workspaces, and the manifests the tool refused.
    fn modules(&self, request: &ProjectRequest<'_>) -> GoModules {
        let mut found = ManifestList::default();
        let mut refused = ManifestRefusals::default();
        for manifest in request.manifests {
            let kind = self.assembler.manifestness_of(&manifest.path);
            if kind == Manifestness::Other {
                continue;
            }
            let manifest_path: Box<str> = manifest.path.as_ref().into();
            match self.manifest.declared(kind, &manifest.text) {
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
        self.assembler.assemble(found, refused)
    }
}

impl<D, M, N, I: Instruments, F, C, L: LinksServicePort, A: ModulesServicePort> ProviderServicePort
    for ProjectUseCaseImpl<D, M, N, I, F, C, L, A>
where
    D: ManifestsServicePort + Send + Sync,
    M: ManifestReadingOutboundPort,
    N: NotesOutboundPort,
    F: FilesServicePort + Send + Sync,
    C: ProjectContextServicePort + Send + Sync,
{
    type Derived = Linked;
    type PerFile = NoPerFileProject;

    fn per_file(&self) -> PerFileHandle<'_, Self::PerFile> {
        PerFileHandle::Unsupported
    }

    fn manifests(&self) -> &'static [ManifestName] {
        self.manifests.names()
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

    fn resolve(&self, request: &ProjectRequest<'_>) -> Result<Resolved<Linked>, ProjectError> {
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
            observed_entries: self.receipt(request.observed_entries).to_vec(),
            refused,
            unlisted: Vec::new(),
            consulted: Vec::new(),
            derived,
        })
    }

    fn package_dependency<Worker>(
        &self,
    ) -> Support<ManifestReader<PackageDependency, Linked, Worker>>
    where
        Worker: ManifestServicePort,
    {
        Support::from(PhantomData::<(PackageDependencyItem, Worker)>)
    }

    fn workspace_member<Worker>(&self) -> Support<ManifestReader<WorkspaceMember, Linked, Worker>>
    where
        Worker: ManifestServicePort,
    {
        Support::from(PhantomData::<(WorkspaceMemberItem, Worker)>)
    }

    fn source_dependency<Worker>(&self) -> Support<ManifestReader<SourceDependency, Linked, Worker>>
    where
        Worker: ManifestServicePort,
    {
        Support::from(PhantomData::<(SourceDependencyItem, Worker)>)
    }

    fn manifest_diagnostic<Worker>(
        &self,
    ) -> Support<ManifestReader<ManifestDiagnostic, Linked, Worker>>
    where
        Worker: ManifestServicePort,
    {
        Support::from(PhantomData::<(ManifestDiagnosticItem, Worker)>)
    }

    fn module_identity<Worker>(&self) -> Support<ManifestReader<ModuleIdentity, Linked, Worker>>
    where
        Worker: ManifestServicePort,
    {
        Support::from(AbsenceCause::NotYetRead)
    }

    fn project_namespace_membership<Worker>(
        &self,
    ) -> Support<ManifestReader<ProjectNamespaceMembership, Linked, Worker>>
    where
        Worker: ManifestServicePort,
    {
        Support::from(AbsenceCause::NotYetRead)
    }

    fn file_package<Worker>(&self) -> Support<ManifestReader<FilePackage, Linked, Worker>>
    where
        Worker: ManifestServicePort,
    {
        Support::from(PhantomData::<(FilePackageItem, Worker)>)
    }

    fn analyzed_source<Worker>(&self) -> Support<ManifestReader<AnalyzedSource, Linked, Worker>>
    where
        Worker: ManifestServicePort,
    {
        Support::from(PhantomData::<(AnalyzedSourceItem, Worker)>)
    }
}

impl<R: RelationsItem, D, I> ManifestRoute<R, D, I> for GoManifests
where
    CatalogMembership: From<[R; 0]>,
    ProjectFileRows: Rows<R::Row>,
{
    const ROUTE: ManifestSelection<ManifestReader<R, D, I>> = ManifestSelection::Registered;
}

impl<P, I: ManifestServicePort> ManifestPlan<P, I> for GoManifests
where
    P: ProviderServicePort<Derived = Linked, PerFile = NoPerFileProject>,
{
    type AnalyzedSource = AnalyzedSourceItem;
    type FilePackage = FilePackageItem;
    type ManifestDiagnostic = ManifestDiagnosticItem;
    type ModuleIdentity = Self;
    type PackageDependency = PackageDependencyItem;
    type ProjectNamespaceMembership = Self;
    type SourceDependency = SourceDependencyItem;
    type WorkspaceMember = WorkspaceMemberItem;
}
