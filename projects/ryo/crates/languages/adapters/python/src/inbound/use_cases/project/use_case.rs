//! The `project` use case implementing `ProviderServicePort`.
use crate::domain::dependencies::interface::DependenciesServicePort;
use crate::domain::fact_notes::types::FileNote;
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
use crate::domain::manifests::interface::{LinksDemand, ManifestsServicePort};
use crate::domain::merging::interface::MergingServicePort;
use crate::domain::packages::interface::PackagesServicePort;
use crate::domain::packages::types::{
    FileValidation, ManifestPath, ManifestValidations, MetadataDemand, Package, PackageList,
    PackageSet, PythonManifestRefusal, Reason as Said,
};
use crate::domain::project_namespace::interface::{
    NamespaceQueriesServicePort as _, ProjectNamespaceServicePort,
};
use crate::domain::project_namespace::types::{
    EntryKind, EntryPresence, EntryShape, IncompleteNoteFiles, MembershipState,
    NamespaceMemberships, ObservedPresence, SearchRoots,
};
use crate::outbound::manifest_reading::types::{ManifestRead, ManifestReadings, RequestedMetadata};
use crate::outbound::module_context::interface::ModuleContextOutboundPort;
use crate::outbound::notes::interface::NotesOutboundPort;
use crate::types::ProjectPorts;
use crate::types::{PythonManifests, PythonPoint};
use core::marker::PhantomData;
use ryo_language::AnalyzedSource;
use ryo_language::CountName;
use ryo_language::FileId;
use ryo_language::FilePackage;
use ryo_language::Instruments;
use ryo_language::ManifestDiagnostic;
use ryo_language::MeasurementCount;
use ryo_language::Missing;
use ryo_language::ModuleIdentity;
use ryo_language::NameText;
use ryo_language::PackageDependency;
use ryo_language::PointName;
use ryo_language::ProjectNamespaceMembership;
use ryo_language::ProjectNamespaceMembershipRow;
use ryo_language::Relation;
use ryo_language::ReportText;
use ryo_language::RowsServicePort as Rows;
use ryo_language::SourceDependency;
use ryo_language::WorkspaceMember;
use ryo_language::author::concepts::files::interface::FilesServicePort;
use ryo_language::author::concepts::project_context::interface::ProjectContextServicePort;
use ryo_language::author::concepts::symbol_table::types::Symbols;
use ryo_language::author::types::ByteSlice;
use ryo_language::author::types::Bytes;
use ryo_language::author::types::EntryObservation;
use ryo_language::author::types::FilePath;
use ryo_language::author::types::ManifestName;
use ryo_language::author::types::ObservedEntries;
use ryo_language::author::types::ObservedEntryState;
use ryo_language::author::types::PrimaryFileRole;
use ryo_language::author::types::ProjectDependency;
use ryo_language::author::types::ProjectEntries;
use ryo_language::author::types::ProjectInventoryCompleteness;
use ryo_language::author::types::ProjectSearchScope;
use ryo_language::author::types::Repository;
use ryo_language::author::types::SourcePath;
use ryo_language::author::types::ToolMessage;
use ryo_language::connection::concepts::manifest::interface::ManifestReader;
use ryo_language::connection::concepts::manifest::interface::ManifestServicePort;
use ryo_language::connection::concepts::manifest::types::ManifestFile;
use ryo_language::connection::concepts::manifest::types::PerFileSupport;
use ryo_language::connection::concepts::manifest::types::ProjectRequest;
use ryo_language::connection::concepts::manifest::types::Refused;
use ryo_language::connection::concepts::manifest::types::Resolved;
use ryo_language::connection::concepts::manifest::types::Support;
use ryo_language::connection::concepts::project_rows::types::ProjectFileRows;
use ryo_language::connection::errors::ProjectError;
use ryo_language::project::concepts::linked::interface::ManifestPlan;
use ryo_language::project::concepts::project_entry::interface::ProjectEntrySource;
use ryo_language::project::concepts::provider::interface::PerFileHandle;
use ryo_language::project::concepts::provider::interface::PerFileServicePort as PerFileProject;
use ryo_language::project::concepts::provider::interface::ProviderServicePort;

/// Shared project entry for grouped requests and the per-file capability.
pub(super) struct ProjectUseCaseImpl<I, H, R, Ports> {
    /// Measuring kit shared by both project entry points.
    instruments: I,
    /// Manifest symbols selected at the registration edge.
    symbols: H,
    /// The selected adapters can append readings but cannot modify prior results.
    readers: R,
    /// Injected collaborators for manifest reading, module context, notes, and measurement.
    ports: Ports,
}

impl<I, H, R, Ports> ProjectUseCaseImpl<I, H, R, Ports> {
    /// Builds `ProjectUseCaseImpl` from its injected ports.
    #[must_use = "returns a value that should be used by the caller"]
    pub(super) const fn new(instruments: I, symbols: H, readers: R, ports: Ports) -> Self {
        Self {
            instruments,
            symbols,
            readers,
            ports,
        }
    }
}

impl<R, C, N, I, F, P, M, L, S, G, A, D, H>
    ProjectUseCaseImpl<I, H, R, ProjectPorts<C, N, F, P, M, L, S, G, A, D>>
where
    F: FilesServicePort + Send + Sync,
    P: ProjectContextServicePort + Send + Sync,
    L: LinksServicePort + Send + Sync,
    M: ManifestsServicePort + Send + Sync,
    S: ProjectNamespaceServicePort + Send + Sync,
    G: MergingServicePort + Send + Sync,
    A: PackagesServicePort + Send + Sync,
    D: DependenciesServicePort + Send + Sync,
    R: Fn(&[ManifestFile], &mut ManifestBatch<'_>) + Send + Sync,
    C: ModuleContextOutboundPort,
    N: NotesOutboundPort,
    I: Instruments,
    H: ManifestServicePort<Kit = I>,
{
    /// Bind one observation snapshot for lookup during this request.
    fn observations<'a>(
        &'a self,
        observed: &'a ObservedEntries,
    ) -> impl Fn(&FilePath, EntryShape) -> ObservedPresence + 'a {
        move |path, shape| self.observed_presence(observed, path, shape)
    }

    /// Bind the declared inventory and any disk fallback for this request.
    fn directory_lookup<'a>(
        &'a self,
        request: &'a ProjectRequest<'_>,
    ) -> impl Fn(&FilePath, EntryShape) -> ObservedPresence + 'a {
        move |path, _| self.known_directory(request, path)
    }

    /// Interprets an observed entry state as an `ObservedPresence` for the requested `shape`.
    fn observed_presence(
        &self,
        observed: &ObservedEntries,
        path: &FilePath,
        shape: EntryShape,
    ) -> ObservedPresence {
        let state = self.ports.project_context.state(observed, path);
        match state {
            ObservedEntryState::Unknown => ObservedPresence::Unobserved,
            ObservedEntryState::File => {
                ObservedPresence::Observed(EntryPresence::from(shape == EntryShape::File))
            }
            ObservedEntryState::Directory => {
                ObservedPresence::Observed(EntryPresence::from(shape == EntryShape::Directory))
            }
            ObservedEntryState::Other | ObservedEntryState::Missing => {
                ObservedPresence::Observed(EntryPresence::Absent)
            }
        }
    }

    /// Determines whether `path` is provably an existing or absent directory from observed entries,
    /// host-supplied Given inventory, or Disk metadata so `candidates()` can prune child probes under
    /// `Absent` parents (REQ-LANGUAGES-8) while preserving full probing under `Unknown` parents.
    fn known_directory(&self, request: &ProjectRequest<'_>, path: &FilePath) -> ObservedPresence {
        if let observed @ ObservedPresence::Observed(_) =
            self.observed_presence(request.observed_entries, path, EntryShape::Directory)
        {
            return observed;
        }
        match request.repository {
            Repository::Given => {
                let mut matched = None;
                for entry in &request.given_inventory.entries {
                    if &entry.path == path {
                        if matched.is_some() {
                            return ObservedPresence::Unobserved;
                        }
                        matched = Some(entry.state);
                    }
                }
                if let Some(state) = matched {
                    return match state {
                        ObservedEntryState::Directory => {
                            ObservedPresence::Observed(EntryPresence::Present)
                        }
                        ObservedEntryState::File
                        | ObservedEntryState::Other
                        | ObservedEntryState::Missing => {
                            ObservedPresence::Observed(EntryPresence::Absent)
                        }
                        ObservedEntryState::Unknown => ObservedPresence::Unobserved,
                    };
                }
                match request.given_inventory.completeness {
                    ProjectInventoryCompleteness::CompleteWithinDeclaredScope => {
                        ObservedPresence::Observed(EntryPresence::Absent)
                    }
                    ProjectInventoryCompleteness::Partial => ObservedPresence::Unobserved,
                }
            }
            Repository::Disk => self.ports.module_context.directory_presence(request, path),
        }
    }

    /// Decodes each serialized per-file note payload into `out`, keeping `FileNote::Absent` for undecodable entries.
    fn decode_notes(&self, raw: &[ByteSlice<'_>], out: &mut Vec<FileNote>) {
        out.clear();
        out.reserve(raw.len());
        for &bytes in raw {
            if let Ok(note) = self.ports.notes.note_in(bytes) {
                out.push(FileNote::Recorded(note));
            } else {
                out.push(FileNote::Absent);
            }
        }
    }

    /// Decodes per-file notes and computes project namespace memberships across search roots.
    fn resolve_namespace_memberships(&self, request: &ProjectRequest<'_>) -> NamespaceMemberships {
        let mut incomplete_notes = Vec::new();
        let notes: Vec<FileNote> = request
            .notes
            .iter()
            .enumerate()
            .map(|(number, &bytes)| {
                if let Ok(note) = self.ports.notes.note_in(bytes) {
                    FileNote::Recorded(note)
                } else {
                    if !<&[u8]>::from(bytes).is_empty() {
                        incomplete_notes
                            .push(FileId::from(u32::try_from(number).unwrap_or(u32::MAX)));
                    }
                    FileNote::Absent
                }
            })
            .collect();
        let roots = self.ports.namespace.imported_roots(&notes);
        {
            let observe = self.observations(request.observed_entries);
            self.ports.namespace.session()(observe)
        }
        .memberships(
            search_roots(request.search_scope),
            &roots,
            IncompleteNoteFiles(incomplete_notes),
        )
    }

    /// Reads requested manifests across all configured adapters, emitting `python.project.manifest`.
    fn read_packages(&self, request: &ProjectRequest<'_>) -> ReadPackages {
        let Some(demand) = classify_demand(request.wanted) else {
            return ReadPackages::default();
        };
        let diagnostics_wanted = !matches!(demand, MetadataDemand::Projection);
        let mark = self
            .instruments
            .enter(PointName::from(PythonPoint::ProjectManifest));
        let mut batch = ManifestBatch {
            files: request.files,
            demand,
            readings: ManifestReadings::default(),
        };
        (self.readers)(request.manifests, &mut batch);
        let ManifestReadings {
            mut validation,
            found,
            mut refused,
            consulted,
            count: read_count,
        } = batch.readings;
        if diagnostics_wanted {
            check_missing_pyprojects(request.files, &mut validation);
        }
        self.instruments.leave(
            mark,
            &[MeasurementCount {
                name: CountName::from(crate::domain::language::constants::COUNT_MANIFESTS),
                value: read_count.0.into(),
            }],
        );
        refused.sort_by(|left, right| left.manifest.cmp(&right.manifest));
        ReadPackages {
            linked: Linked {
                packages: PackageSet {
                    packages: self.ports.merging.merged(PackageList(found)).0,
                    refused,
                },
                manifest_validation: validation,
                ..Linked::default()
            },
            consulted,
        }
    }
}

/// Extracts explicit search roots from `scope`, or `Undeclared` when undeclared.
fn search_roots(scope: &ProjectSearchScope) -> SearchRoots<'_> {
    match scope {
        ProjectSearchScope::Undeclared => SearchRoots::Undeclared,
        ProjectSearchScope::Declared(roots) => SearchRoots::Declared(roots.as_slice()),
    }
}

impl<R, C, N, I, F, P, M, L, S, G, A, D, H> PerFileProject
    for ProjectUseCaseImpl<I, H, R, ProjectPorts<C, N, F, P, M, L, S, G, A, D>>
where
    F: FilesServicePort + Send + Sync,
    P: ProjectContextServicePort + Send + Sync,
    L: LinksServicePort + Send + Sync,
    M: ManifestsServicePort + Send + Sync,
    S: ProjectNamespaceServicePort + Send + Sync,
    G: MergingServicePort + Send + Sync,
    A: PackagesServicePort + Send + Sync,
    D: DependenciesServicePort + Send + Sync,
    R: Fn(&[ManifestFile], &mut ManifestBatch<'_>) + Send + Sync,
    C: ModuleContextOutboundPort,
    N: NotesOutboundPort,
    I: Instruments,
    H: ManifestServicePort<Kit = I>,
{
    const SUPPORT: PerFileSupport = PerFileSupport::Supported;
    const RELATIONS: &'static [Relation] = &[Relation::ProjectNamespaceMembership];

    fn file_entries(
        &self,
        request: &ProjectRequest<'_>,
        file: FileId,
        bytes: &Bytes,
        out: &mut ProjectEntries,
    ) {
        let Ok(note) = self.ports.notes.note_in(ByteSlice::from(bytes)) else {
            return;
        };
        let roots: Vec<_> = self
            .ports
            .namespace
            .imported_roots_of(file, &note)
            .into_iter()
            .collect();
        out.0.extend(
            self.ports.namespace.session()(self.directory_lookup(request))
                .candidates(search_roots(request.search_scope), &roots),
        );
    }

    fn file_rows(
        &self,
        request: &ProjectRequest<'_>,
        file: FileId,
        bytes: &Bytes,
        observed: &ObservedEntries,
        symbols: &mut Symbols,
        rows: &mut ProjectFileRows,
    ) -> Result<Resolved, ProjectError> {
        let mut incomplete = Vec::new();
        let roots: Vec<_> = if let Ok(note) = self.ports.notes.note_in(ByteSlice::from(bytes)) {
            self.ports
                .namespace
                .imported_roots_of(file, &note)
                .into_iter()
                .collect()
        } else {
            if !<&[u8]>::from(ByteSlice::from(bytes)).is_empty() {
                incomplete.push(file);
            }
            Vec::new()
        };
        let found = self.ports.namespace.session()(self.observations(observed)).memberships(
            search_roots(request.search_scope),
            &roots,
            IncompleteNoteFiles(incomplete),
        );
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
                root: self
                    .symbols
                    .intern(symbols, NameText::from(membership.root.0.as_ref())),
                path: self
                    .symbols
                    .intern(symbols, NameText::from(membership.path.0.as_ref())),
                membership: self.symbols.intern(symbols, NameText::from(state)),
                kind: self.symbols.intern(symbols, NameText::from(kind)),
            };
            Rows::<ProjectNamespaceMembershipRow>::write(rows, row);
        }
        Ok(Resolved {
            refused: Vec::new(),
            unlisted: Vec::new(),
            consulted: Vec::new(),
            observed_entries: self.ports.project_context.receipt(observed).to_vec(),
            derived: (),
        })
    }
}

impl<R, C, N, I, F, P, M, L, S, G, A, D, H> ProviderServicePort
    for ProjectUseCaseImpl<I, H, R, ProjectPorts<C, N, F, P, M, L, S, G, A, D>>
where
    F: FilesServicePort + Send + Sync,
    P: ProjectContextServicePort + Send + Sync,
    L: LinksServicePort + Send + Sync,
    M: ManifestsServicePort + Send + Sync,
    S: ProjectNamespaceServicePort + Send + Sync,
    G: MergingServicePort + Send + Sync,
    A: PackagesServicePort + Send + Sync,
    D: DependenciesServicePort + Send + Sync,
    R: Fn(&[ManifestFile], &mut ManifestBatch<'_>) + Send + Sync,
    C: ModuleContextOutboundPort,
    N: NotesOutboundPort,
    I: Instruments,
    H: ManifestServicePort<Kit = I>,
{
    type Derived = Linked;
    type PerFile = Self;

    fn per_file(&self) -> PerFileHandle<'_, Self::PerFile> {
        PerFileHandle::Supported(self)
    }

    fn manifests(&self) -> &'static [ManifestName] {
        self.ports.manifest_names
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
        ProjectEntrySource::Provider(self, |project, request, out| {
            if !request
                .wanted
                .contains(&Relation::ProjectNamespaceMembership)
            {
                return;
            }
            let mut notes = Vec::new();
            project.decode_notes(request.notes, &mut notes);
            let roots = project.ports.namespace.imported_roots(&notes);
            out.0.extend(
                project.ports.namespace.session()(project.directory_lookup(request))
                    .candidates(search_roots(request.search_scope), &roots),
            );
        })
    }

    fn receipt<'a>(&'a self, observed: &'a ObservedEntries) -> &'a [EntryObservation] {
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
        } = self.read_packages(request);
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
                .instruments
                .enter(PointName::from(PythonPoint::ProjectContext));
            let context_result = self.ports.module_context.resolve(request);
            let consulted_count = context_result.as_ref().map_or(0_u64, |ctx| {
                u64::try_from(ctx.consulted.len()).unwrap_or(u64::MAX)
            });
            self.instruments.leave(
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
        Support::from(PhantomData::<(ModuleIdentityItem, Worker)>)
    }

    fn project_namespace_membership<Worker>(
        &self,
    ) -> Support<ManifestReader<ProjectNamespaceMembership, Linked, Worker>>
    where
        Worker: ManifestServicePort,
    {
        Support::from(PhantomData::<(ProjectNamespaceMembershipItem, Worker)>)
    }
}

impl<P, I: ManifestServicePort> ManifestPlan<P, I> for PythonManifests
where
    P: ProviderServicePort<Derived = Linked>,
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

/// Manifest reading outputs bundled with all consulted manifest dependencies.
#[derive(Default)]
pub(super) struct ReadPackages {
    /// Linked package and validation data.
    pub(super) linked: Linked,
    /// Manifest dependencies consulted during reading (such as `-r` includes).
    pub(super) consulted: Vec<ProjectDependency>,
}

/// Classifies the manifest metadata demand implied by `wanted` relations.
#[must_use = "returns the metadata demand and whether projection/diagnostics are requested"]
fn classify_demand(wanted: &[Relation]) -> Option<MetadataDemand> {
    let projection_wanted = wanted.iter().any(|relation| {
        matches!(
            relation,
            Relation::PackageDependency
                | Relation::WorkspaceMember
                | Relation::SourceDependency
                | Relation::FilePackage
                | Relation::AnalyzedSource
        )
    });
    let diagnostics_wanted = wanted.contains(&Relation::ManifestDiagnostic);
    let demand = match (projection_wanted, diagnostics_wanted) {
        (true, true) => MetadataDemand::Both,
        (true, false) => MetadataDemand::Projection,
        (false, true) => MetadataDemand::Diagnostics,
        (false, false) => return None,
    };
    Some(demand)
}

/// Marks any `pyproject.toml` file in `files` not observed by a metadata validator as incomplete.
fn check_missing_pyprojects(files: &[FilePath], validation: &mut ManifestValidations) {
    for (index, file) in files.iter().enumerate() {
        if file.as_ref().rsplit('/').next() == Some(crate::domain::packages::constants::PYPROJECT)
            && !validation.files.iter().any(|observed| {
                matches!(
                    usize::try_from(u32::from(observed.file)),
                    Ok(position) if position == index
                )
            })
        {
            validation.incomplete.push(Said(
                format!(
                    "{}{}",
                    crate::domain::packages::constants::VALIDATOR_DID_NOT_OBSERVE,
                    file.as_ref()
                )
                .into(),
            ));
        }
    }
}

impl<'a> Extend<(&'a ManifestFile, ManifestRead)> for ManifestBatch<'_> {
    fn extend<T>(&mut self, iter: T)
    where
        T: IntoIterator<Item = (&'a ManifestFile, ManifestRead)>,
    {
        let out = &mut self.readings;
        for (manifest, mut reading) in iter {
            out.count.0 = out.count.0.saturating_add(1);
            out.consulted.append(&mut reading.consulted);
            record_reading(
                self.files,
                manifest,
                reading,
                &mut out.found,
                &mut out.refused,
                &mut out.validation,
            );
        }
    }
}
/// Records one manifest adapter reading into `found`, `refused`, and `validation`.
fn record_reading(
    files: &[FilePath],
    manifest: &ManifestFile,
    reading: ManifestRead,
    found: &mut Vec<Package>,
    refused: &mut Vec<PythonManifestRefusal>,
    validation: &mut ManifestValidations,
) {
    if let Some(result) = reading.validation
        && let Some(index) = files.iter().position(|file| file == &manifest.path)
    {
        if let Ok(index) = u32::try_from(index) {
            validation.files.push(FileValidation {
                file: FileId::from(index),
                validation: result,
            });
        } else {
            validation.incomplete.push(Said(
                crate::domain::packages::constants::FILE_IDENTITY_EXCEEDS_CATALOG.into(),
            ));
        }
    }
    match reading.declaration {
        Some(Ok(declared)) => found.push(Package {
            manifest: ManifestPath(manifest.path.as_ref().into()),
            declared,
        }),
        Some(Err(error))
            if !refused
                .iter()
                .any(|each| each.manifest.0.as_ref() == manifest.path.as_ref()) =>
        {
            refused.push(PythonManifestRefusal {
                manifest: ManifestPath(manifest.path.as_ref().into()),
                reason: Said(error.to_string().into()),
            });
        }
        Some(Err(_)) | None => {}
    }
}

/// Primary paths, metadata requirements and accumulated results of one batch.
pub(crate) struct ManifestBatch<'a> {
    /// Paths with file identities for diagnostics.
    files: &'a [FilePath],
    /// Demand for primary files.
    demand: MetadataDemand,
    /// Results in adapter order.
    readings: ManifestReadings,
}

impl From<(&ManifestBatch<'_>, &ManifestFile)> for RequestedMetadata {
    fn from((batch, file): (&ManifestBatch<'_>, &ManifestFile)) -> Self {
        Self(if batch.files.contains(&file.path) {
            Some(batch.demand)
        } else if !matches!(batch.demand, MetadataDemand::Diagnostics) {
            Some(MetadataDemand::Projection)
        } else {
            None
        })
    }
}
