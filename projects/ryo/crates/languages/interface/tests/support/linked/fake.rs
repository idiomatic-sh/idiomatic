//! Captured linked adapter for language interface replays.

use crate::language_capture::FixtureManifest;
use ryo_language::author::service::AuthorService;
use ryo_language::project::interface::ProjectUseCase;
use ryo_language::{
    AbsenceCause, ByteSlice, Bytes, DependencyKind, DependencyOrigin, FileId, FilePath, Flag,
    ManifestName, ManifestReader, NameText, ObservedEntries, Optionality, PackageDependency,
    PrimaryFileRole, ProjectEntries, ProjectError, ProjectRequest, Refused, Relation, Resolved,
    RowWriter, Rows, SourcePath, Support, Symbol, SymbolTable as _, Symbols, ToolMessage,
    WorkspaceMember, WorkspaceMemberRow, absent, reads_manifests,
};

/// Manifest basenames recognized across the four corpora.
pub(crate) static MANIFEST_NAMES: &[ManifestName] = &[
    ManifestName::literal(b"pyproject.toml"),
    ManifestName::literal(b"package.json"),
    ManifestName::literal(b"Cargo.toml"),
];

/// Derived workspace membership pair produced by `BenchProject::resolve`.
#[derive(Clone, Copy)]
struct DerivedMember {
    /// Manifest file id owning the workspace.
    workspace: FileId,
    /// Member package file id.
    package: FileId,
}

/// Derived package dependency entry produced by `BenchProject::resolve`.
#[derive(Clone)]
struct DerivedDependency {
    /// Declaring manifest file id.
    source: FileId,
    /// Dependency spelling to intern into `Symbols`.
    package_name: String,
}

/// Derived repository model produced by `BenchProject::resolve`.
#[derive(Clone, Default)]
pub(crate) struct DerivedProject {
    /// Workspace member pairs read by `WorkspaceMembersReader`.
    members: Vec<DerivedMember>,
    /// Package dependencies read by `PackageDepsReader`.
    dependencies: Vec<DerivedDependency>,
}

/// Manifest reader for `WorkspaceMember` declared via `ryo_language::reads!`.
pub(crate) struct WorkspaceMembersReader;

ryo_language::reads! {
    WorkspaceMembersReader => WorkspaceMember, manifests(DerivedProject) |input, _symbols|
    model members: &[DerivedMember] = (Some(input.derived.members.as_slice())) {
        each (members.iter().copied()) as pair {
            row {
                workspace: value(pair.workspace),
                package: value(pair.package),
            }
        }
    }
}

/// Manifest reader for `PackageDependency` declared via `ryo_language::reads!`.
struct PackageDepsReader;

ryo_language::reads! {
    PackageDepsReader => PackageDependency, manifests(DerivedProject) |input, symbols|
    model deps: &[DerivedDependency] = (Some(input.derived.dependencies.as_slice())) {
        each (deps.iter()) as dep {
            given dep_sym = AuthorService::symbol_table().intern_derived(
                symbols,
                ByteSlice::default(),
                NameText::from(dep.package_name.as_str()),
            );
            row {
                source: value(dep.source),
                target: value(FileId::NO_FILE),
                binding: value(dep_sym),
                package: value(dep_sym),
                kind: value(DependencyKind::Normal),
                condition: value(Symbol::NO_SYMBOL),
                optional: value(Optionality::Required),
                origin: value(DependencyOrigin::Registry),
                requirement: value(Symbol::NO_SYMBOL),
                exact: value(Flag::Lowered),
                branch: value(Symbol::NO_SYMBOL),
                tag: value(Symbol::NO_SYMBOL),
                revision: value(Symbol::NO_SYMBOL),
                interpreter: value(Symbol::NO_SYMBOL),
                catalog: value(Symbol::NO_SYMBOL),
                replacement: value(Symbol::NO_SYMBOL),
            }
        }
    }
}

/// Benchmark `ProjectUseCase` resolving corpus manifest inventories and per-file project rows.
pub(crate) struct BenchProject {
    /// Corpus manifest records.
    pub(crate) manifests: Vec<FixtureManifest>,
}

impl ryo_language::PerFileProject for BenchProject {
    const SUPPORT: ryo_language::PerFileSupport = ryo_language::PerFileSupport::Supported;
    const RELATIONS: &'static [Relation] = &[Relation::WorkspaceMember];

    fn file_entries(
        &self,
        _request: &ProjectRequest<'_>,
        file: FileId,
        _bytes: &Bytes,
        out: &mut ProjectEntries,
    ) {
        let index = usize::try_from(u32::from(file)).unwrap_or(usize::MAX);
        if let Some(manifest) = self.manifests.get(index) {
            out.0.push(FilePath::from(manifest.path.clone()));
        }
    }

    fn file_rows(
        &self,
        request: &ProjectRequest<'_>,
        file: FileId,
        _bytes: &Bytes,
        _observed: &ObservedEntries,
        _symbols: &mut Symbols,
        rows: &mut impl RowWriter,
    ) -> Result<Resolved, ProjectError> {
        let index = usize::try_from(u32::from(file)).unwrap_or(usize::MAX);
        if let Some(manifest) = self.manifests.get(index) {
            let ws_id = FileId::from(manifest.workspace_file);
            for &member in &manifest.member_files {
                Rows::<WorkspaceMemberRow>::write(
                    rows,
                    WorkspaceMemberRow {
                        workspace: ws_id,
                        package: FileId::from(member),
                    },
                );
            }
        }
        Ok(Resolved {
            refused: Vec::new(),
            unlisted: Vec::new(),
            consulted: Vec::new(),
            observed_entries: request.observed_entries.as_slice().to_vec(),
            derived: (),
        })
    }
}

impl ProjectUseCase for BenchProject {
    type Derived = DerivedProject;
    type PerFile = Self;

    fn receipt<'a>(
        &'a self,
        observed: &'a ObservedEntries,
    ) -> &'a [ryo_language::EntryObservation] {
        observed.as_slice()
    }

    fn per_file(&self) -> ryo_language::PerFileHandle<'_, Self::PerFile> {
        ryo_language::PerFileHandle::Supported(self)
    }

    fn manifests(&self) -> &'static [ManifestName] {
        MANIFEST_NAMES
    }

    fn primary_role(&self, path: SourcePath<'_>) -> PrimaryFileRole {
        if MANIFEST_NAMES
            .iter()
            .any(|name| path.as_ref().ends_with(<&str>::from(*name)))
        {
            PrimaryFileRole::Configuration
        } else {
            PrimaryFileRole::Source
        }
    }

    fn entry_source(&self) -> ryo_language::ProjectEntrySource<'_, Self> {
        ryo_language::ProjectEntrySource::Provider(self, |_project, request, out| {
            for manifest in request.manifests {
                out.0.push(manifest.path.clone());
            }
        })
    }

    fn resolve(
        &self,
        request: &ProjectRequest<'_>,
    ) -> Result<Resolved<Self::Derived>, ProjectError> {
        let mut derived = DerivedProject::default();
        let mut refused = Vec::new();
        for manifest in &self.manifests {
            if manifest.refused {
                refused.push(Refused {
                    path: FilePath::from(manifest.path.clone()),
                    reason: ToolMessage::from("manifest syntax refused".to_owned()),
                });
                continue;
            }
            let ws_id = FileId::from(manifest.workspace_file);
            for &member in &manifest.member_files {
                derived.members.push(DerivedMember {
                    workspace: ws_id,
                    package: FileId::from(member),
                });
            }
            for dep in &manifest.dependencies {
                derived.dependencies.push(DerivedDependency {
                    source: ws_id,
                    package_name: dep.clone(),
                });
            }
        }
        Ok(Resolved {
            refused,
            unlisted: Vec::new(),
            consulted: Vec::new(),
            observed_entries: request.observed_entries.as_slice().to_vec(),
            derived,
        })
    }

    fn package_dependency<Worker>(
        &self,
    ) -> Support<ManifestReader<PackageDependency, Self::Derived, Worker>>
    where
        Worker: ryo_language::Instruments,
    {
        reads_manifests::<PackageDepsReader, _>()
    }

    fn workspace_member<Worker>(
        &self,
    ) -> Support<ManifestReader<WorkspaceMember, Self::Derived, Worker>>
    where
        Worker: ryo_language::Instruments,
    {
        reads_manifests::<WorkspaceMembersReader, _>()
    }

    fn source_dependency<Worker>(
        &self,
    ) -> Support<ManifestReader<ryo_language::SourceDependency, Self::Derived, Worker>>
    where
        Worker: ryo_language::Instruments,
    {
        absent(AbsenceCause::NoManifests)
    }

    fn analyzed_source<Worker>(
        &self,
    ) -> Support<ManifestReader<ryo_language::AnalyzedSource, Self::Derived, Worker>>
    where
        Worker: ryo_language::Instruments,
    {
        absent(AbsenceCause::NoManifests)
    }

    fn file_package<Worker>(
        &self,
    ) -> Support<ManifestReader<ryo_language::FilePackage, Self::Derived, Worker>>
    where
        Worker: ryo_language::Instruments,
    {
        absent(AbsenceCause::NoManifests)
    }

    fn module_identity<Worker>(
        &self,
    ) -> Support<ManifestReader<ryo_language::ModuleIdentity, Self::Derived, Worker>>
    where
        Worker: ryo_language::Instruments,
    {
        absent(AbsenceCause::NoManifests)
    }

    fn project_namespace_membership<Worker>(
        &self,
    ) -> Support<ManifestReader<ryo_language::ProjectNamespaceMembership, Self::Derived, Worker>>
    where
        Worker: ryo_language::Instruments,
    {
        absent(AbsenceCause::NoManifests)
    }

    fn manifest_diagnostic<Worker>(
        &self,
    ) -> Support<ManifestReader<ryo_language::ManifestDiagnostic, Self::Derived, Worker>>
    where
        Worker: ryo_language::Instruments,
    {
        absent(AbsenceCause::NoManifests)
    }
}

use ryo_language::{Missing, PackageDependencyRow, ReportText};
/// Counts manifest rows and retains the ordered source file identities.
#[derive(Default)]
pub(crate) struct ProjectRowCounter {
    /// Source identifiers in delivery order.
    pub(crate) sources: Vec<FileId>,
    /// An unrequested row or partial report was observed.
    pub(crate) unexpected: bool,
    /// Total `workspace-member` rows observed.
    pub(crate) workspace_rows: u64,
    /// Total `package-dependency` rows observed.
    pub(crate) dep_rows: u64,
}

/// Reject all other deliveries when verifying a source-only request.
macro_rules! project_sink_arm {
    (workspace_member $($rest:tt)*) => {};
    (analyzed_source $($rest:tt)*) => {};
    (package_dependency $($rest:tt)*) => {};
    ($module:ident item $item:ident, row { $( #[$doc:meta] )* $row:ident }, $($rest:tt)*) => {
        impl Rows<::ryo_relations::catalog::types::$row> for ProjectRowCounter {
            fn write(&mut self, _row: ::ryo_relations::catalog::types::$row) {
                self.unexpected = true;
            }
            fn partial(&mut self, _report: ReportText<'_>, _missing: Missing) {
                self.unexpected = true;
            }
            fn partial_at(&mut self, _file: FileId, _report: ReportText<'_>, _missing: Missing) {
                self.unexpected = true;
            }
        }
    };
}

/// Expands `project_sink_arm` across the catalog.
macro_rules! project_sink_other_rows {
    ( $( $group:ident { $( $variant:ident $module:ident $row:ident $column:ident ; )* } )* ) => {
        $( $( ::ryo_relations::$module!(project_sink_arm, $module); )* )*
    };
}

ryo_relations::each_relation!(project_sink_other_rows);

impl Rows<ryo_language::AnalyzedSourceRow> for ProjectRowCounter {
    fn write(&mut self, row: ryo_language::AnalyzedSourceRow) {
        self.sources.push(row.path);
    }
    fn partial(&mut self, _report: ReportText<'_>, _missing: Missing) {
        self.unexpected = true;
    }
    fn partial_at(&mut self, _file: FileId, _report: ReportText<'_>, _missing: Missing) {
        self.unexpected = true;
    }
}

impl Rows<WorkspaceMemberRow> for ProjectRowCounter {
    fn write(&mut self, _row: WorkspaceMemberRow) {
        self.workspace_rows = self.workspace_rows.saturating_add(1_u64);
    }

    fn partial(&mut self, _report: ReportText<'_>, _missing: Missing) {
        self.unexpected = true;
    }

    fn partial_at(&mut self, _file: FileId, _report: ReportText<'_>, _missing: Missing) {
        self.unexpected = true;
    }
}

impl Rows<PackageDependencyRow> for ProjectRowCounter {
    fn write(&mut self, _row: PackageDependencyRow) {
        self.dep_rows = self.dep_rows.saturating_add(1_u64);
    }

    fn partial(&mut self, _report: ReportText<'_>, _missing: Missing) {
        self.unexpected = true;
    }

    fn partial_at(&mut self, _file: FileId, _report: ReportText<'_>, _missing: Missing) {
        self.unexpected = true;
    }
}
