//! The `project` use case: resolves package manifests and configuration references, and, when requested,
//! source dependencies and analyzed sources from per-file notes.
use crate::domain::catalogs::interface::CatalogsServicePort;
use crate::domain::language::constants::TYPESCRIPT_MANIFESTS;
use crate::domain::links::interface::LinksServicePort;
use crate::domain::links::types::Linked;
use crate::domain::links::types::TypeScriptFileNote;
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
use ryo_language::AbsenceCause;
use ryo_language::AnalyzedSource;
use ryo_language::CatalogMembership;
use ryo_language::FilePackage;
use ryo_language::Instruments;
use ryo_language::ManifestDiagnostic;
use ryo_language::ModuleIdentity;
use ryo_language::NameText;
use ryo_language::PackageDependency;
use ryo_language::PointName;
use ryo_language::ProjectNamespaceMembership;
use ryo_language::RelationsItem;
use ryo_language::RowsServicePort;
use ryo_language::SourceDependency;
use ryo_language::WorkspaceMember;
use ryo_language::author::concepts::files::interface::FilesServicePort;
use ryo_language::author::concepts::project_context::interface::ProjectContextServicePort;
use ryo_language::author::types::EntryObservation;
use ryo_language::author::types::FilePath;
use ryo_language::author::types::ManifestName;
use ryo_language::author::types::ObservedEntries;
use ryo_language::author::types::PrimaryFileRole;
use ryo_language::author::types::SourcePath;
use ryo_language::author::types::ToolMessage;
use ryo_language::connection::concepts::manifest::interface::ManifestReader;
use ryo_language::connection::concepts::manifest::interface::ManifestServicePort;
use ryo_language::connection::concepts::manifest::types::ManifestFile;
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
use std::marker::PhantomData;

/// The last component of a project manifest path.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ManifestBasename<'a> {
    /// A filename that a reader can claim.
    Named(NameText<'a>),
    /// An empty path or a trailing separator has no filename.
    Missing,
}

/// A single bound reader contributes facts only for the basenames it claims.
trait ReadMatchingServicePort: ManifestReadingOutboundPort {
    /// Runs one manifest reader over `manifest` when its basename matches, recording facts or a deduplicated refusal.
    fn read_matching(
        &self,
        candidates: &[FilePath],
        file_name: ManifestBasename<'_>,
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
        file_name: ManifestBasename<'_>,
        manifest: &ManifestFile,
        facts: &mut Vec<Fact>,
        refused: &mut Vec<Refused>,
    ) {
        let ManifestBasename::Named(file_name) = file_name else {
            return;
        };
        if !self
            .claims()
            .iter()
            .any(|name| <&str>::from(*name) == <&str>::from(file_name))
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

/// `project`, implementing `ryo_language::project::concepts::provider::interface::ProviderServicePort`.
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

impl<I, Npm, Pnpm, Bun, Config, N, M, P, C, L, X, F> ProviderServicePort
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
    C: CatalogsServicePort + Send + Sync,
    L: LinksServicePort + Send + Sync,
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
            let file_name = match manifest.path.as_ref().rsplit(SEPARATOR).next() {
                Some(name) if !name.is_empty() => ManifestBasename::Named(name.into()),
                _ => ManifestBasename::Missing,
            };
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
        packages.entries = self.ports.packages.assembled(facts.into()).0;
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
                    notes.push(TypeScriptFileNote::Present(note));
                } else {
                    notes.push(TypeScriptFileNote::Absent);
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

    fn source_dependency<Worker>(&self) -> Support<ManifestReader<SourceDependency, Linked, Worker>>
    where
        Worker: ManifestServicePort,
    {
        Support::from(PhantomData::<(SourceDependencyItem, Worker)>)
    }

    fn analyzed_source<Worker>(&self) -> Support<ManifestReader<AnalyzedSource, Linked, Worker>>
    where
        Worker: ManifestServicePort,
    {
        Support::from(PhantomData::<(AnalyzedSourceItem, Worker)>)
    }
}

impl<R: RelationsItem, D, I> ManifestRoute<R, D, I> for TypeScriptManifests
where
    CatalogMembership: From<[R; 0]>,
    ProjectFileRows: RowsServicePort<R::Row>,
{
    const ROUTE: ManifestSelection<ManifestReader<R, D, I>> = ManifestSelection::Registered;
}

impl<P, I: ManifestServicePort> ManifestPlan<P, I> for TypeScriptManifests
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
