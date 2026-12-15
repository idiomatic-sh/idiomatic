//! The `project` use case: resolves package manifests and configuration references, and, when requested,
//! source dependencies and analyzed sources from per-file notes.
use crate::domain::catalogs::interface::ResolveCatalogs;
use crate::domain::language::constants::TYPESCRIPT_MANIFESTS;
use crate::domain::links::interface::ResolveLinks;
use crate::domain::links::types::Linked;
use crate::domain::manifests::collections::manifests::analyzed_source::item::AnalyzedSourceItem;
use crate::domain::manifests::collections::manifests::file_package::item::FilePackageItem;
use crate::domain::manifests::collections::manifests::manifest_diagnostic::item::ManifestDiagnosticItem;
use crate::domain::manifests::collections::manifests::package_dependency::item::PackageDependencyItem;
use crate::domain::manifests::collections::manifests::source_dependency::item::SourceDependencyItem;
use crate::domain::manifests::collections::manifests::workspace_member::item::WorkspaceMemberItem;
use crate::domain::manifests::interface::{LinksDemand, ManifestsServicePort};
use crate::domain::packages::constants::SEPARATOR;
use crate::domain::packages::interface::PackagesServicePort;
use crate::domain::packages::types::{Fact, ManifestPath, PackageSet};
use crate::outbound::manifest_reading::interface::ManifestReadingOutboundPort;
use crate::outbound::manifest_reading::types::ManifestRequest;
use crate::outbound::notes::interface::NotesOutboundPort;
use crate::types::{ProjectPorts, TypeScriptManifests};
use ryo_language::project::interface::ProjectUseCase;
use ryo_language::{
    AbsenceCause, AnalyzedSource, EntryObservation, FilePackage, FilePath, FilesServicePort,
    Instruments, ManifestDiagnostic, ManifestFile, ManifestName, ManifestPlan, ManifestReader,
    ModuleIdentity, NameText, NoPerFileProject, ObservedEntries, PackageDependency, PerFileHandle,
    PointName, PrimaryFileRole, ProjectContextServicePort, ProjectEntrySource, ProjectError,
    ProjectNamespaceMembership, ProjectRequest, Refused, RegisteredManifest, Resolved,
    SourceDependency, SourcePath, Support, ToolMessage, WorkspaceMember,
};

/// A single bound reader contributes facts only for the basenames it claims.
trait ReadMatchingServicePort: ManifestReadingOutboundPort {
    /// Runs one manifest reader over `manifest` when its basename matches, recording facts or a deduplicated refusal.
    fn read_matching(
        &self,
        candidates: &[FilePath],
        file_name: Option<NameText<'_>>,
        manifest: &ManifestFile,
        facts: &mut Vec<Fact>,
        refused: &mut Vec<Refused>,
    );
}

impl<A> ReadMatchingServicePort for A
where
    A: ManifestReadingOutboundPort,
{
    fn read_matching(
        &self,
        candidates: &[FilePath],
        file_name: Option<NameText<'_>>,
        manifest: &ManifestFile,
        facts: &mut Vec<Fact>,
        refused: &mut Vec<Refused>,
    ) {
        if !self
            .claims()
            .iter()
            .any(|name| Some(<&str>::from(*name)) == file_name.map(<&str>::from))
        {
            return;
        }
        match self.declared(ManifestRequest {
            manifest,
            candidates,
        }) {
            Ok(declared) => facts.push(Fact {
                manifest: ManifestPath(manifest.path.as_ref().to_owned().into()),
                about: self.about(manifest),
                declared,
            }),
            Err(error) => {
                if !refused.iter().any(|entry| entry.path == manifest.path) {
                    refused.push(Refused {
                        path: manifest.path.clone(),
                        reason: ToolMessage::from(error.to_string()),
                    });
                }
            }
        }
    }
}

/// `project`, implementing `ryo_language::project::interface::ProjectUseCase`.
pub(super) struct ProjectUseCaseImpl<I, Ports> {
    /// The instrument kit supplied by the language composition root.
    instruments: I,
    /// Injected collaborators for manifest reading and note decoding.
    ports: Ports,
}

impl<I, Ports> ProjectUseCaseImpl<I, Ports> {
    /// Builds the project reader from its injected ports.
    #[must_use = "returns a value that should be used by the caller"]
    pub(super) const fn new(instruments: I, ports: Ports) -> Self {
        Self { instruments, ports }
    }
}

impl<I, Npm, Pnpm, Bun, Config, N, M, P, C, L, X, F> ProjectUseCase
    for ProjectUseCaseImpl<I, ProjectPorts<Npm, Pnpm, Bun, Config, N, M, P, C, L, X, F>>
where
    I: Instruments,
    Npm: ManifestReadingOutboundPort + 'static,
    Pnpm: ManifestReadingOutboundPort + 'static,
    Bun: ManifestReadingOutboundPort + 'static,
    Config: ManifestReadingOutboundPort + 'static,
    N: NotesOutboundPort,
    M: ManifestsServicePort<Instruments = I>,
    P: PackagesServicePort<Instruments = I>,
    C: ResolveCatalogs + Send + Sync,
    L: ResolveLinks + Send + Sync,
    X: ProjectContextServicePort + Send + Sync,
    F: FilesServicePort + Send + Sync,
{
    type Derived = Linked;
    type PerFile = NoPerFileProject;

    fn per_file(&self) -> PerFileHandle<'_, Self::PerFile> {
        PerFileHandle::Unsupported
    }

    fn manifests(&self) -> &'static [ManifestName] {
        TYPESCRIPT_MANIFESTS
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
                self.ports
                    .files
                    .primary_role_from_manifests(path, self.manifests().iter().copied())
            },
        )
    }

    fn entry_source(&self) -> ProjectEntrySource<'_, Self> {
        ProjectEntrySource::Absent
    }

    fn receipt<'a>(&'a self, observed: &'a ObservedEntries) -> &'a [EntryObservation] {
        self.ports.context.receipt(observed)
    }

    fn resolve(&self, request: &ProjectRequest<'_>) -> Result<Resolved<Linked>, ProjectError> {
        let mut packages = PackageSet::default();
        let candidates: Vec<FilePath> = request
            .manifests
            .iter()
            .map(|manifest| manifest.path.clone())
            .collect();
        let mut facts = Vec::new();
        for manifest in request.manifests {
            let file_name = manifest
                .path
                .as_ref()
                .rsplit(SEPARATOR)
                .next()
                .map(NameText::from);
            self.ports.npm.read_matching(
                &candidates,
                file_name,
                manifest,
                &mut facts,
                &mut packages.refused,
            );
            self.ports.pnpm.read_matching(
                &candidates,
                file_name,
                manifest,
                &mut facts,
                &mut packages.refused,
            );
            self.ports.bun.read_matching(
                &candidates,
                file_name,
                manifest,
                &mut facts,
                &mut packages.refused,
            );
            self.ports.tsconfig.read_matching(
                &candidates,
                file_name,
                manifest,
                &mut facts,
                &mut packages.refused,
            );
        }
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
        Worker: Instruments,
    {
        ryo_language::reads_manifests::<
            <TypeScriptManifests as ManifestPlan<Self>>::PackageDependency,
            _,
        >()
    }

    fn workspace_member<Worker>(&self) -> Support<ManifestReader<WorkspaceMember, Linked, Worker>>
    where
        Worker: Instruments,
    {
        ryo_language::reads_manifests::<
            <TypeScriptManifests as ManifestPlan<Self>>::WorkspaceMember,
            _,
        >()
    }

    fn manifest_diagnostic<Worker>(
        &self,
    ) -> Support<ManifestReader<ManifestDiagnostic, Linked, Worker>>
    where
        Worker: Instruments,
    {
        ryo_language::reads_manifests::<
            <TypeScriptManifests as ManifestPlan<Self>>::ManifestDiagnostic,
            _,
        >()
    }

    fn module_identity<Worker>(&self) -> Support<ManifestReader<ModuleIdentity, Linked, Worker>>
    where
        Worker: Instruments,
    {
        ryo_language::absent(AbsenceCause::NotYetRead)
    }

    fn project_namespace_membership<Worker>(
        &self,
    ) -> Support<ManifestReader<ProjectNamespaceMembership, Linked, Worker>>
    where
        Worker: Instruments,
    {
        ryo_language::absent(AbsenceCause::NotYetRead)
    }

    fn file_package<Worker>(&self) -> Support<ManifestReader<FilePackage, Linked, Worker>>
    where
        Worker: Instruments,
    {
        ryo_language::reads_manifests::<<TypeScriptManifests as ManifestPlan<Self>>::FilePackage, _>(
        )
    }

    fn source_dependency<Worker>(&self) -> Support<ManifestReader<SourceDependency, Linked, Worker>>
    where
        Worker: Instruments,
    {
        ryo_language::reads_manifests::<
            <TypeScriptManifests as ManifestPlan<Self>>::SourceDependency,
            _,
        >()
    }

    fn analyzed_source<Worker>(&self) -> Support<ManifestReader<AnalyzedSource, Linked, Worker>>
    where
        Worker: Instruments,
    {
        ryo_language::reads_manifests::<
            <TypeScriptManifests as ManifestPlan<Self>>::AnalyzedSource,
            _,
        >()
    }
}

impl<P> ManifestPlan<P> for TypeScriptManifests
where
    P: ProjectUseCase<Derived = Linked, PerFile = NoPerFileProject>,
{
    type AnalyzedSource = AnalyzedSourceItem;
    type FilePackage = FilePackageItem;
    type ManifestDiagnostic = ManifestDiagnosticItem;
    type ModuleIdentity = RegisteredManifest;
    type PackageDependency = PackageDependencyItem;
    type ProjectNamespaceMembership = RegisteredManifest;
    type SourceDependency = SourceDependencyItem;
    type WorkspaceMember = WorkspaceMemberItem;
}
