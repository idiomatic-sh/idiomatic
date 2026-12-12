//! The `project` use case: resolves package manifests and configuration references, and, when requested,
//! source dependencies and analyzed sources from per-file notes.

use crate::domain::catalogs::interface::ResolveCatalogs as _;
use crate::domain::catalogs::types::CatalogResolver;
use crate::domain::links::interface::ResolveLinks as _;
use crate::domain::links::types::{LinkResolver, Linked};
use crate::domain::manifests::collections::manifests::{
    analyzed_source::item::AnalyzedSourceItem, file_package::item::FilePackageItem,
    manifest_diagnostic::item::ManifestDiagnosticItem,
    package_dependency::item::PackageDependencyItem, source_dependency::item::SourceDependencyItem,
    workspace_member::item::WorkspaceMemberItem,
};
use crate::domain::manifests::interface::{LinksDemand, Manifests as _};
use crate::domain::manifests::service::ManifestsService;
use crate::domain::packages::interface::AssemblePackages as _;
use crate::domain::packages::types::PackageAssembler;
use crate::domain::packages::types::{Fact, PackageSet};
use crate::outbound::notes::interface::NotesPort;
use ryo_language::project::interface::ProjectUseCase;
use ryo_language::{
    AbsenceCause, FilePath, Files as _, FilesService, ManifestFile, ManifestName, ManifestReader,
    NoPerFileProject, PrimaryFileRole, ProjectContext as _, ProjectContextService, ProjectError,
    ProjectRequest, Refused, Resolved, SourcePath, Support, absent, reads_manifests,
};

/// Static dispatch over the manifest adapters of one TypeScript project request.
pub(crate) trait ManifestReaders: Send + Sync + 'static {
    /// Returns the static list of manifest file basenames claimed by these readers.
    fn manifests(&self) -> &'static [ManifestName];

    /// Reads all claimed `manifests` using `candidates` for workspace-member glob expansion,
    /// recording declared facts in `facts` and refused manifests in `refused`.
    fn read_all(
        &self,
        candidates: &[FilePath],
        manifests: &[ManifestFile],
        facts: &mut Vec<Fact>,
        refused: &mut Vec<Refused>,
    );
}

/// Collaborators injected into the TypeScript project use case.
#[derive(Debug)]
pub(crate) struct ProjectPorts<R, N, I> {
    /// Select whether project resolution must link source imports.
    pub(crate) manifests: ManifestsService<I>,
    /// Assembles package facts from all manifest readers.
    pub(crate) packages: PackageAssembler<I>,
    /// Resolves dependencies against workspace catalogs.
    pub(crate) catalogs: CatalogResolver<I>,
    /// Links import notes against the assembled packages.
    pub(crate) links: LinkResolver<I>,
    /// Manifest readers factory.
    pub(crate) readers: R,
    /// Per-file note codec.
    pub(crate) notes: N,
}

/// `project`, implementing `ryo_language::project::interface::ProjectUseCase`.
pub(crate) struct ProjectContract<R, N, I> {
    /// The instrument kit supplied by the language composition root.
    instruments: I,
    /// Injected collaborators for manifest reading and note decoding.
    ports: ProjectPorts<R, N, I>,
}

impl<R, N, I: ryo_language::Instruments> ProjectContract<R, N, I>
where
    R: ManifestReaders,
    N: NotesPort,
{
    /// Builds `ProjectContract` from its injected ports.
    #[must_use = "returns a value that should be used by the caller"]
    pub(crate) const fn new(instruments: I, ports: ProjectPorts<R, N, I>) -> Self {
        Self { instruments, ports }
    }
}

impl<R, N, I: ryo_language::Instruments> ProjectUseCase for ProjectContract<R, N, I>
where
    R: ManifestReaders,
    N: NotesPort,
{
    type Derived = Linked;
    type PerFile = NoPerFileProject;

    fn per_file(&self) -> ryo_language::PerFileHandle<'_, Self::PerFile> {
        ryo_language::PerFileHandle::Unsupported
    }

    fn manifests(&self) -> &'static [ManifestName] {
        self.ports.readers.manifests()
    }

    fn primary_role(&self, path: SourcePath<'_>) -> PrimaryFileRole {
        self.instruments.measure(
            ryo_language::PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(ProjectContract.primary_role)
            )),
            || {
                FilesService::new(&self.instruments)
                    .primary_role_from_manifests(path, self.manifests().iter().copied())
            },
        )
    }

    fn entry_source(&self) -> ryo_language::ProjectEntrySource<'_, Self> {
        ryo_language::ProjectEntrySource::Absent
    }

    fn resolve(&self, request: &ProjectRequest<'_>) -> Result<Resolved<Linked>, ProjectError> {
        let mut packages = PackageSet::default();
        let candidates: Vec<FilePath> = request
            .manifests
            .iter()
            .map(|manifest| manifest.path.clone())
            .collect();
        let mut facts = Vec::new();
        self.ports.readers.read_all(
            &candidates,
            request.manifests,
            &mut facts,
            &mut packages.refused,
        );
        packages.entries = self.ports.packages.assembled(facts);
        let unresolved = self.ports.catalogs.resolved(&mut packages);
        packages.refused.extend(unresolved);
        packages
            .entries
            .sort_by(|left, right| left.manifest.cmp(&right.manifest));
        packages
            .refused
            .sort_by(|left, right| left.path.as_ref().cmp(right.path.as_ref()));
        let refused = packages.refused.clone();
        let derived = if self.ports.manifests.links_demand(request.wanted) == LinksDemand::Needed {
            let mut notes = Vec::with_capacity(request.notes.len());
            for &bytes in request.notes {
                if let Ok(note) = self.ports.notes.note_in(bytes) {
                    notes.push(Some(note));
                } else {
                    notes.push(None);
                }
            }
            self.ports.links.linked(request.files, &notes, packages)
        } else {
            Linked {
                packages,
                ..Linked::default()
            }
        };
        Ok(Resolved {
            observed_entries: ProjectContextService.receipt(request.observed_entries),
            refused,
            unlisted: Vec::new(),
            consulted: Vec::new(),
            derived,
        })
    }

    fn package_dependency<Worker>(
        &self,
    ) -> Support<ManifestReader<ryo_language::PackageDependency, Linked, Worker>>
    where
        Worker: ryo_language::Instruments,
    {
        reads_manifests::<
            <TypeScriptManifests as ryo_language::ManifestPlan<Self>>::PackageDependency,
            _,
        >()
    }

    fn workspace_member<Worker>(
        &self,
    ) -> Support<ManifestReader<ryo_language::WorkspaceMember, Linked, Worker>>
    where
        Worker: ryo_language::Instruments,
    {
        reads_manifests::<
            <TypeScriptManifests as ryo_language::ManifestPlan<Self>>::WorkspaceMember,
            _,
        >()
    }

    fn manifest_diagnostic<Worker>(
        &self,
    ) -> Support<ManifestReader<ryo_language::ManifestDiagnostic, Linked, Worker>>
    where
        Worker: ryo_language::Instruments,
    {
        reads_manifests::<
            <TypeScriptManifests as ryo_language::ManifestPlan<Self>>::ManifestDiagnostic,
            _,
        >()
    }

    fn module_identity<Worker>(
        &self,
    ) -> Support<ManifestReader<ryo_language::ModuleIdentity, Linked, Worker>>
    where
        Worker: ryo_language::Instruments,
    {
        absent(AbsenceCause::NotYetRead)
    }

    fn project_namespace_membership<Worker>(
        &self,
    ) -> Support<ManifestReader<ryo_language::ProjectNamespaceMembership, Linked, Worker>>
    where
        Worker: ryo_language::Instruments,
    {
        absent(AbsenceCause::NotYetRead)
    }

    fn file_package<Worker>(
        &self,
    ) -> Support<ManifestReader<ryo_language::FilePackage, Linked, Worker>>
    where
        Worker: ryo_language::Instruments,
    {
        reads_manifests::<<TypeScriptManifests as ryo_language::ManifestPlan<Self>>::FilePackage, _>(
        )
    }

    fn source_dependency<Worker>(
        &self,
    ) -> Support<ManifestReader<ryo_language::SourceDependency, Linked, Worker>>
    where
        Worker: ryo_language::Instruments,
    {
        reads_manifests::<
            <TypeScriptManifests as ryo_language::ManifestPlan<Self>>::SourceDependency,
            _,
        >()
    }

    fn analyzed_source<Worker>(
        &self,
    ) -> Support<ManifestReader<ryo_language::AnalyzedSource, Linked, Worker>>
    where
        Worker: ryo_language::Instruments,
    {
        reads_manifests::<
            <TypeScriptManifests as ryo_language::ManifestPlan<Self>>::AnalyzedSource,
            _,
        >()
    }
}

/// Compile each manifest dispatch against the TypeScript project model.
pub(crate) struct TypeScriptManifests;

impl<R, N, I: ryo_language::Instruments> ryo_language::ManifestPlan<ProjectContract<R, N, I>>
    for TypeScriptManifests
where
    R: ManifestReaders,
    N: NotesPort,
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
