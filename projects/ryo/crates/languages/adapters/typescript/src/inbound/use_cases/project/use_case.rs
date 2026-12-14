//! The `project` use case: resolves package manifests and configuration references, and, when requested,
//! source dependencies and analyzed sources from per-file notes.

use crate::domain::catalogs::interface::ResolveCatalogs;
use crate::domain::language::constants::TYPESCRIPT_MANIFESTS;
use crate::domain::links::interface::ResolveLinks;
use crate::domain::links::types::Linked;
use crate::domain::manifests::collections::manifests::{
    analyzed_source::item::AnalyzedSourceItem, file_package::item::FilePackageItem,
    manifest_diagnostic::item::ManifestDiagnosticItem,
    package_dependency::item::PackageDependencyItem, source_dependency::item::SourceDependencyItem,
    workspace_member::item::WorkspaceMemberItem,
};
use crate::domain::manifests::interface::{LinksDemand, Manifests};
use crate::domain::packages::constants::SEPARATOR;
use crate::domain::packages::interface::AssemblePackages;
use crate::domain::packages::types::PackageSet;
use crate::domain::packages::types::{Fact, ManifestPath};
use crate::outbound::manifest_reading::interface::ManifestReadingPort;
use crate::outbound::notes::interface::NotesPort;
use crate::types::ProjectPorts;
use crate::types::TypeScriptManifestReader;
use crate::types::TypeScriptManifests;
use ryo_language::project::interface::ProjectUseCase;
use ryo_language::{
    AbsenceCause, FilePath, ManifestName, ManifestReader, NoPerFileProject, PrimaryFileRole,
    ProjectContext, ProjectError, ProjectRequest, Resolved, SourcePath, Support, absent,
    reads_manifests,
};
use ryo_language::{ManifestFile, NameText, Refused, ToolMessage};

/// Static dispatch over the manifest adapters of one TypeScript project request.
pub(crate) trait ManifestReadersServicePort: Send + Sync + 'static {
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

/// A single bound reader contributes facts only for the basenames it claims.
trait ReadMatchingServicePort: ManifestReadingPort {
    /// Runs one manifest reader over `manifest` when its basename matches, recording facts or a deduplicated refusal.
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
        match self.declared(crate::outbound::manifest_reading::types::ManifestRequest {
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

impl<A> ReadMatchingServicePort for A where A: ManifestReadingPort {}

impl<N, P, B, T> ManifestReadersServicePort for TypeScriptManifestReader<N, P, B, T>
where
    N: ManifestReadingPort + 'static,
    P: ManifestReadingPort + 'static,
    B: ManifestReadingPort + 'static,
    T: ManifestReadingPort + 'static,
{
    fn manifests(&self) -> &'static [ManifestName] {
        TYPESCRIPT_MANIFESTS
    }

    fn read_all(
        &self,
        candidates: &[FilePath],
        manifests: &[ManifestFile],
        facts: &mut Vec<Fact>,
        refused: &mut Vec<Refused>,
    ) {
        for manifest in manifests {
            let file_name = manifest
                .path
                .as_ref()
                .rsplit(SEPARATOR)
                .next()
                .map(NameText::from);
            self.npm
                .read_matching(candidates, file_name, manifest, facts, refused);
            self.pnpm
                .read_matching(candidates, file_name, manifest, facts, refused);
            self.bun
                .read_matching(candidates, file_name, manifest, facts, refused);
            self.tsconfig
                .read_matching(candidates, file_name, manifest, facts, refused);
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

impl<I, R, N, M, P, C, L, X, F> ProjectUseCase
    for ProjectUseCaseImpl<I, ProjectPorts<R, N, M, P, C, L, X, F>>
where
    I: ryo_language::Instruments,
    R: ManifestReadersServicePort,
    N: NotesPort,
    M: Manifests + Send + Sync,
    P: AssemblePackages + Send + Sync,
    C: ResolveCatalogs + Send + Sync,
    L: ResolveLinks + Send + Sync,
    X: ProjectContext + Send + Sync,
    F: ryo_language::Files + Send + Sync,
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
            observed_entries: self.ports.context.receipt(request.observed_entries),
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

impl<P> ryo_language::ManifestPlan<P> for TypeScriptManifests
where
    P: ProjectUseCase<Derived = Linked, PerFile = NoPerFileProject>,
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
