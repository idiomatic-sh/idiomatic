//! The `project` use case implementing `ryo_language::project::interface::ProjectUseCase`.

use super::service::{ProjectPorts, ReadPackages, ReaderFactory};
use crate::domain::dependencies::interface::DependenciesServicePort;
use crate::domain::fact_notes::types::Note;
use crate::domain::manifests::interface::LinksDemand;
use crate::domain::packages::interface::PackagesServicePort;
use crate::types::PythonManifests;

use crate::domain::links::interface::LinksServicePort;
use crate::domain::links::types::Linked;
use crate::domain::manifests::collections::manifests::analyzed_source::item::AnalyzedSourceItem;
use crate::domain::manifests::collections::manifests::file_package::item::FilePackageItem;
use crate::domain::manifests::collections::manifests::manifest_diagnostic::item::ManifestDiagnosticItem;
use crate::domain::manifests::collections::manifests::module_identity::item::ModuleIdentityItem;
use crate::domain::manifests::collections::manifests::package_dependency::item::PackageDependencyItem;
use crate::domain::manifests::collections::manifests::project_namespace_membership::item::ProjectNamespaceMembershipItem;
use crate::domain::manifests::collections::manifests::source_dependency::item::SourceDependencyItem;
use crate::domain::manifests::collections::manifests::workspace_member::item::WorkspaceMemberItem;
use crate::domain::manifests::interface::ManifestsServicePort;
use crate::domain::merging::interface::MergingServicePort;
use crate::domain::project_namespace::interface::ProjectNamespaceServicePort;
use crate::domain::project_namespace::types::{
    EntryKind, EntryPresence, EntryShape, MembershipState,
};
use crate::outbound::module_context::interface::ModuleContextPort;
use crate::outbound::notes::interface::NotesPort;
use crate::types::PythonPoint;
use ryo_language::project::interface::{PerFileProject, ProjectUseCase};
use ryo_language::{
    ByteSlice, Bytes, CountName, FileId, FilePath, Instruments, ManifestName, ManifestReader,
    MeasurementCount, Missing, NameText, ObservedEntries, ObservedEntryState, PointName,
    PrimaryFileRole, ProjectEntries, ProjectError, ProjectInventoryCompleteness,
    ProjectNamespaceMembershipRow, ProjectRequest, ProjectSearchScope, Refused, Relation,
    ReportText, Repository, Resolved, RowWriter, Rows, SourcePath, Support, SymbolTable as _,
    SymbolTableService, Symbols, ToolMessage,
};

/// `project`, implementing `ryo_language::project::interface::ProjectUseCase`.
pub(super) struct ProjectUseCaseImpl<R, C, N, I, F, P, M, L, S, G, A, D> {
    /// Injected collaborators for manifest reading, module context, notes, and measurement.
    ports: ProjectPorts<R, C, N, I, F, P, M, L, S, G, A, D>,
}

impl<R, C, N, I, F, P, M, L, S, G, A, D> ProjectUseCaseImpl<R, C, N, I, F, P, M, L, S, G, A, D>
where
    F: ryo_language::FilesServicePort + Send + Sync,
    P: ryo_language::ProjectContextServicePort + Send + Sync,
    L: LinksServicePort + Send + Sync,
    M: ManifestsServicePort + Send + Sync,
    S: ProjectNamespaceServicePort + Send + Sync,
    G: MergingServicePort + Send + Sync,
    A: PackagesServicePort + Send + Sync,
    D: DependenciesServicePort + Send + Sync,
    R: ReaderFactory,
    C: ModuleContextPort,
    N: NotesPort,
    I: Instruments,
{
    /// Builds `ProjectUseCaseImpl` from its injected ports.
    #[must_use = "returns a value that should be used by the caller"]
    pub(super) const fn new(ports: ProjectPorts<R, C, N, I, F, P, M, L, S, G, A, D>) -> Self {
        Self { ports }
    }

    /// Interprets an observed entry state as an `EntryPresence` for the requested `shape`.
    fn observed_presence(
        &self,
        observed: &ObservedEntries,
        path: &FilePath,
        shape: EntryShape,
    ) -> Option<EntryPresence> {
        let state = self.ports.project_context.state(observed, path);
        match state {
            ObservedEntryState::Unknown => None,
            ObservedEntryState::File => Some(EntryPresence::from(shape == EntryShape::File)),
            ObservedEntryState::Directory => {
                Some(EntryPresence::from(shape == EntryShape::Directory))
            }
            ObservedEntryState::Other | ObservedEntryState::Missing => Some(EntryPresence::Absent),
        }
    }

    /// Determines whether `path` is provably an existing or absent directory from observed entries,
    /// host-supplied Given inventory, or Disk metadata so `candidates()` can prune child probes under
    /// `Absent` parents (REQ-LANGUAGES-8) while preserving full probing under `Unknown` parents.
    fn known_directory(
        &self,
        request: &ProjectRequest<'_>,
        path: &FilePath,
    ) -> Option<EntryPresence> {
        if let Some(observed) =
            self.observed_presence(request.observed_entries, path, EntryShape::Directory)
        {
            return Some(observed);
        }
        match request.repository {
            Repository::Given => {
                let mut matched = None;
                for entry in &request.given_inventory.entries {
                    if &entry.path == path {
                        if matched.is_some() {
                            return None;
                        }
                        matched = Some(entry.state);
                    }
                }
                if let Some(state) = matched {
                    return match state {
                        ObservedEntryState::Directory => Some(EntryPresence::Present),
                        ObservedEntryState::File
                        | ObservedEntryState::Other
                        | ObservedEntryState::Missing => Some(EntryPresence::Absent),
                        ObservedEntryState::Unknown => None,
                    };
                }
                match request.given_inventory.completeness {
                    ProjectInventoryCompleteness::CompleteWithinDeclaredScope => {
                        Some(EntryPresence::Absent)
                    }
                    ProjectInventoryCompleteness::Partial => None,
                }
            }
            Repository::Disk => self.ports.module_context.directory_presence(request, path),
        }
    }

    /// Decodes each serialized per-file note payload into `out`, keeping `None` for undecodable entries.
    fn decode_notes(&self, raw: &[ByteSlice<'_>], out: &mut Vec<Option<Note>>) {
        out.clear();
        out.reserve(raw.len());
        for &bytes in raw {
            if let Ok(note) = self.ports.notes.note_in(bytes) {
                out.push(Some(note));
            } else {
                out.push(None);
            }
        }
    }

    /// Decodes per-file notes and computes project namespace memberships across search roots.
    fn resolve_namespace_memberships(
        &self,
        request: &ProjectRequest<'_>,
    ) -> crate::domain::project_namespace::types::NamespaceMemberships {
        let mut incomplete_notes = Vec::new();
        let notes: Vec<Option<Note>> = request
            .notes
            .iter()
            .enumerate()
            .map(|(number, &bytes)| {
                if let Ok(note) = self.ports.notes.note_in(bytes) {
                    Some(note)
                } else {
                    if !<&[u8]>::from(bytes).is_empty() {
                        incomplete_notes
                            .push(FileId::from(u32::try_from(number).unwrap_or(u32::MAX)));
                    }
                    None
                }
            })
            .collect();
        let roots = self.ports.namespace.imported_roots(&notes);
        self.ports.namespace.memberships(
            search_roots(request.search_scope),
            &roots,
            incomplete_notes,
            |path, shape| self.observed_presence(request.observed_entries, path, shape),
        )
    }
}

/// Extracts explicit search roots from `scope`, or `None` when undeclared.
fn search_roots(scope: &ProjectSearchScope) -> Option<&[FilePath]> {
    match scope {
        ProjectSearchScope::Undeclared => None,
        ProjectSearchScope::Declared(roots) => Some(roots.as_slice()),
    }
}

impl<R, C, N, I, F, P, M, L, S, G, A, D> PerFileProject
    for ProjectUseCaseImpl<R, C, N, I, F, P, M, L, S, G, A, D>
where
    F: ryo_language::FilesServicePort + Send + Sync,
    P: ryo_language::ProjectContextServicePort + Send + Sync,
    L: LinksServicePort + Send + Sync,
    M: ManifestsServicePort + Send + Sync,
    S: ProjectNamespaceServicePort + Send + Sync,
    G: MergingServicePort + Send + Sync,
    A: PackagesServicePort + Send + Sync,
    D: DependenciesServicePort + Send + Sync,
    R: ReaderFactory,
    C: ModuleContextPort,
    N: NotesPort,
    I: Instruments,
{
    const SUPPORT: ryo_language::PerFileSupport = ryo_language::PerFileSupport::Supported;
    const RELATIONS: &'static [Relation] = &[Relation::ProjectNamespaceMembership];

    fn file_entries(
        &self,
        request: &ProjectRequest<'_>,
        file: FileId,
        bytes: &Bytes,
        out: &mut ProjectEntries,
    ) {
        let Ok(note) = self.ports.notes.note_in(bytes.as_slice()) else {
            return;
        };
        let roots: Vec<_> = self
            .ports
            .namespace
            .imported_roots_of(file, &note)
            .into_iter()
            .collect();
        out.0.extend(self.ports.namespace.candidates(
            search_roots(request.search_scope),
            &roots,
            |path| self.known_directory(request, path),
        ));
    }

    fn file_rows(
        &self,
        request: &ProjectRequest<'_>,
        file: FileId,
        bytes: &Bytes,
        observed: &ObservedEntries,
        symbols: &mut Symbols,
        rows: &mut impl RowWriter,
    ) -> Result<Resolved, ProjectError> {
        let mut incomplete = Vec::new();
        let roots: Vec<_> = if let Ok(note) = self.ports.notes.note_in(bytes.as_slice()) {
            self.ports
                .namespace
                .imported_roots_of(file, &note)
                .into_iter()
                .collect()
        } else {
            if !<&[u8]>::from(bytes.as_slice()).is_empty() {
                incomplete.push(file);
            }
            Vec::new()
        };
        let found = self.ports.namespace.memberships(
            search_roots(request.search_scope),
            &roots,
            incomplete,
            |path, shape| self.observed_presence(observed, path, shape),
        );
        let intern = |table: &mut Symbols, text: NameText<'_>| {
            SymbolTableService.intern_derived(table, ByteSlice::from(&[][..]), text)
        };
        for incomplete_file in &found.incomplete_notes {
            Rows::<ProjectNamespaceMembershipRow>::partial_at(
                rows,
                *incomplete_file,
                ReportText::from(crate::domain::project_namespace::constants::UNKNOWN_NOTES),
                Missing::Any,
            );
        }
        for membership in &found.rows {
            if membership.state == MembershipState::Unknown {
                Rows::<ProjectNamespaceMembershipRow>::partial_at(
                    rows,
                    membership.file,
                    ReportText::from(crate::domain::project_namespace::constants::UNKNOWN_CONTEXT),
                    Missing::Any,
                );
            }
            let state = match membership.state {
                MembershipState::Present => crate::domain::project_namespace::constants::PRESENT,
                MembershipState::Absent => crate::domain::project_namespace::constants::ABSENT,
                MembershipState::Unknown => crate::domain::project_namespace::constants::UNKNOWN,
            };
            let kind = match membership.kind {
                EntryKind::Module => {
                    crate::domain::manifests::collections::manifests::project_namespace_membership::constants::MODULE
                }
                EntryKind::Package => {
                    crate::domain::manifests::collections::manifests::project_namespace_membership::constants::PACKAGE
                }
                EntryKind::Namespace => {
                    crate::domain::manifests::collections::manifests::project_namespace_membership::constants::NAMESPACE
                }
                EntryKind::Absent => {
                    crate::domain::manifests::collections::manifests::project_namespace_membership::constants::ABSENT
                }
                EntryKind::Unknown => crate::domain::language::constants::UNKNOWN,
            };
            let row = ProjectNamespaceMembershipRow {
                file: membership.file,
                root: intern(symbols, NameText::from(membership.root.0.as_ref())),
                path: intern(symbols, NameText::from(membership.path.0.as_ref())),
                membership: intern(symbols, NameText::from(state)),
                kind: intern(symbols, NameText::from(kind)),
            };
            Rows::<ProjectNamespaceMembershipRow>::write(rows, row);
        }
        Ok(Resolved {
            refused: Vec::new(),
            unlisted: Vec::new(),
            consulted: Vec::new(),
            observed_entries: self.receipt(observed).to_vec(),
            derived: (),
        })
    }
}

impl<R, C, N, I, F, P, M, L, S, G, A, D> ProjectUseCase
    for ProjectUseCaseImpl<R, C, N, I, F, P, M, L, S, G, A, D>
where
    F: ryo_language::FilesServicePort + Send + Sync,
    P: ryo_language::ProjectContextServicePort + Send + Sync,
    L: LinksServicePort + Send + Sync,
    M: ManifestsServicePort + Send + Sync,
    S: ProjectNamespaceServicePort + Send + Sync,
    G: MergingServicePort + Send + Sync,
    A: PackagesServicePort + Send + Sync,
    D: DependenciesServicePort + Send + Sync,
    R: ReaderFactory,
    C: ModuleContextPort,
    N: NotesPort,
    I: Instruments,
{
    type Derived = Linked;
    type PerFile = Self;

    fn per_file(&self) -> ryo_language::PerFileHandle<'_, Self::PerFile> {
        ryo_language::PerFileHandle::Supported(self)
    }

    fn manifests(&self) -> &'static [ManifestName] {
        self.ports.readers.manifests()
    }

    fn primary_role(&self, path: SourcePath<'_>) -> PrimaryFileRole {
        self.ports.instruments.measure(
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

    fn entry_source(&self) -> ryo_language::ProjectEntrySource<'_, Self> {
        ryo_language::ProjectEntrySource::Provider(self, |project, request, out| {
            if !request
                .wanted
                .contains(&Relation::ProjectNamespaceMembership)
            {
                return;
            }
            let mut notes = Vec::new();
            project.decode_notes(request.notes, &mut notes);
            let roots = project.ports.namespace.imported_roots(&notes);
            out.0.extend(project.ports.namespace.candidates(
                search_roots(request.search_scope),
                &roots,
                |path| project.known_directory(request, path),
            ));
        })
    }

    fn receipt<'a>(
        &'a self,
        observed: &'a ObservedEntries,
    ) -> &'a [ryo_language::EntryObservation] {
        self.ports.project_context.receipt(observed)
    }

    fn resolve(&self, request: &ProjectRequest<'_>) -> Result<Resolved<Linked>, ProjectError> {
        let ReadPackages {
            linked:
                Linked {
                    packages,
                    manifest_validation: validation,
                    ..
                },
            mut consulted,
        } = self.ports.read_packages(request);
        let refused = packages
            .refused
            .iter()
            .map(|each| Refused {
                path: FilePath::from(each.manifest.0.as_ref().to_owned()),
                reason: ToolMessage::from(each.reason.0.as_ref().to_owned()),
            })
            .collect();
        let mut derived =
            if self.ports.manifests.links_demand(request.wanted) == LinksDemand::Needed {
                let mut notes = Vec::new();
                self.decode_notes(request.notes, &mut notes);
                self.ports.links.linked(request.files, &notes, packages)
            } else {
                Linked {
                    packages,
                    ..Linked::default()
                }
            };
        if request.wanted.contains(&Relation::ModuleIdentity) {
            let mark = self
                .ports
                .instruments
                .enter(PointName::from(PythonPoint::ProjectContext));
            let context_result = self.ports.module_context.resolve(request);
            let consulted_count = context_result.as_ref().map_or(0_u64, |ctx| {
                u64::try_from(ctx.consulted.len()).unwrap_or(u64::MAX)
            });
            self.ports.instruments.leave(
                mark,
                &[MeasurementCount {
                    name: CountName::from(crate::domain::language::constants::COUNT_CONSULTED),
                    value: consulted_count.into(),
                }],
            );
            derived.module_context = context_result?;
        }
        derived.manifest_validation = validation;
        if request.wanted.contains(&Relation::PackageDependency) {
            derived.wirings = self
                .ports
                .dependencies
                .wirings_in(request.files, &derived.packages);
        }
        if request.wanted.contains(&Relation::WorkspaceMember) {
            derived.holdings = self
                .ports
                .packages
                .holdings_in(request.files, &derived.packages);
        }
        if request.wanted.contains(&Relation::FilePackage) {
            derived.placements = self
                .ports
                .packages
                .placed_in(request.files, &derived.packages);
        }
        if request
            .wanted
            .contains(&Relation::ProjectNamespaceMembership)
        {
            derived.namespace_memberships = self.resolve_namespace_memberships(request);
        }
        consulted.extend(derived.module_context.consulted.iter().cloned());
        consulted.sort_by(|left, right| left.path.cmp(&right.path));
        consulted.dedup();
        Ok(Resolved {
            refused,
            unlisted: Vec::new(),
            consulted,
            observed_entries: self.receipt(request.observed_entries).to_vec(),
            derived,
        })
    }

    fn package_dependency<Worker>(
        &self,
    ) -> Support<ManifestReader<ryo_language::PackageDependency, Linked, Worker>>
    where
        Worker: Instruments,
    {
        ryo_language::reads_manifests::<
            <PythonManifests as ryo_language::ManifestPlan<Self>>::PackageDependency,
            _,
        >()
    }

    fn workspace_member<Worker>(
        &self,
    ) -> Support<ManifestReader<ryo_language::WorkspaceMember, Linked, Worker>>
    where
        Worker: Instruments,
    {
        ryo_language::reads_manifests::<
            <PythonManifests as ryo_language::ManifestPlan<Self>>::WorkspaceMember,
            _,
        >()
    }

    fn source_dependency<Worker>(
        &self,
    ) -> Support<ManifestReader<ryo_language::SourceDependency, Linked, Worker>>
    where
        Worker: Instruments,
    {
        ryo_language::reads_manifests::<
            <PythonManifests as ryo_language::ManifestPlan<Self>>::SourceDependency,
            _,
        >()
    }

    fn file_package<Worker>(
        &self,
    ) -> Support<ManifestReader<ryo_language::FilePackage, Linked, Worker>>
    where
        Worker: Instruments,
    {
        ryo_language::reads_manifests::<
            <PythonManifests as ryo_language::ManifestPlan<Self>>::FilePackage,
            _,
        >()
    }

    fn analyzed_source<Worker>(
        &self,
    ) -> Support<ManifestReader<ryo_language::AnalyzedSource, Linked, Worker>>
    where
        Worker: Instruments,
    {
        ryo_language::reads_manifests::<
            <PythonManifests as ryo_language::ManifestPlan<Self>>::AnalyzedSource,
            _,
        >()
    }

    fn manifest_diagnostic<Worker>(
        &self,
    ) -> Support<ManifestReader<ryo_language::ManifestDiagnostic, Linked, Worker>>
    where
        Worker: Instruments,
    {
        ryo_language::reads_manifests::<
            <PythonManifests as ryo_language::ManifestPlan<Self>>::ManifestDiagnostic,
            _,
        >()
    }

    fn module_identity<Worker>(
        &self,
    ) -> Support<ManifestReader<ryo_language::ModuleIdentity, Linked, Worker>>
    where
        Worker: Instruments,
    {
        ryo_language::reads_manifests::<
            <PythonManifests as ryo_language::ManifestPlan<Self>>::ModuleIdentity,
            _,
        >()
    }

    fn project_namespace_membership<Worker>(
        &self,
    ) -> Support<ManifestReader<ryo_language::ProjectNamespaceMembership, Linked, Worker>>
    where
        Worker: Instruments,
    {
        ryo_language::reads_manifests::<
            <PythonManifests as ryo_language::ManifestPlan<Self>>::ProjectNamespaceMembership,
            _,
        >()
    }
}

impl<P> ryo_language::ManifestPlan<P> for PythonManifests
where
    P: ProjectUseCase<Derived = Linked> + PerFileProject,
{
    type AnalyzedSource = AnalyzedSourceItem;
    type FilePackage = FilePackageItem;
    type ManifestDiagnostic = ManifestDiagnosticItem;
    type ModuleIdentity = ModuleIdentityItem;
    type PackageDependency = PackageDependencyItem;
    type ProjectNamespaceMembership = ProjectNamespaceMembershipItem;
    type SourceDependency = SourceDependencyItem;
    type WorkspaceMember = WorkspaceMemberItem;
}
