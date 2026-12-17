//! Captured linked adapter for language interface replays.
use crate::author_fixture;
use crate::connection_fake::ConnFactory;
use crate::language_capture::FixtureManifest;
use core::marker::PhantomData;
use instrumentation::Off;
use ryo_language::author::concepts::symbol_table::interface::SymbolTableServicePort as _;
use ryo_language::author::concepts::symbol_table::types::Symbols;
use ryo_language::author::types::{
    ByteSlice, Bytes, EntryObservation, FilePath, ManifestName, ObservedEntries, PrimaryFileRole,
    ProjectEntries, SourcePath, ToolMessage,
};
use ryo_language::connection::concepts::language_port::interface::LanguagePortServicePort;
use ryo_language::connection::concepts::languages::types::Languages;
use ryo_language::connection::concepts::manifest::interface::ManifestServicePort;
use ryo_language::connection::concepts::manifest::types::{
    ManifestReader, PerFileSupport, ProjectRequest, Refused, Resolved, Support,
};
use ryo_language::connection::concepts::project_rows::types::ProjectFileRows;
use ryo_language::connection::concepts::{language_port, languages, project_rows, vocabulary};
use ryo_language::connection::errors::ProjectError;
use ryo_language::project::concepts::project_entry::interface::ProjectEntrySource;
use ryo_language::project::concepts::provider::interface::PerFileHandle;
use ryo_language::project::concepts::provider::interface::PerFileServicePort as PerFileProject;
use ryo_language::project::concepts::provider::interface::ProviderServicePort as ProjectUseCase;
use ryo_relations::catalog::schema::{
    AnalyzedSource, AnalyzedSourceRow, FilePackage, ManifestDiagnostic, ModuleIdentity,
    PackageDependency, PackageDependencyRow, ProjectNamespaceMembership, SourceDependency,
    WorkspaceMember, WorkspaceMemberRow,
};
use ryo_relations::catalog::types::Relation;
use ryo_relations::cells::types::{FileId, Flag};
use ryo_relations::row_writer::types::{Missing, ReportText};
use ryo_relations::rows::interface::RowsServicePort as Rows;
use ryo_relations::terms::types::{
    AbsenceCause, DependencyKind, DependencyOrigin, Optionality, Symbol,
};
use ryo_replay::{OperationId, RecordingKit, ReplayError};
use ryo_table::table::types::NameText;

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
            given dep_sym = author_fixture::table().intern_derived(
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

impl PerFileProject for BenchProject {
    const SUPPORT: PerFileSupport = PerFileSupport::Supported;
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
        rows: &mut ProjectFileRows,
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
            observed_entries: request.observed_entries.as_ref().to_vec(),
            derived: (),
        })
    }
}

impl ProjectUseCase for BenchProject {
    type Derived = DerivedProject;
    type PerFile = Self;

    fn receipt<'a>(&'a self, observed: &'a ObservedEntries) -> &'a [EntryObservation] {
        observed.as_ref()
    }

    fn per_file(&self) -> PerFileHandle<'_, Self::PerFile> {
        PerFileHandle::Supported(self)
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

    fn entry_source(&self) -> ProjectEntrySource<'_, Self> {
        ProjectEntrySource::Provider(self, |_project, request, out| {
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
            observed_entries: request.observed_entries.as_ref().to_vec(),
            derived,
        })
    }

    fn package_dependency<Worker>(
        &self,
    ) -> Support<ManifestReader<PackageDependency, Self::Derived, Worker>>
    where
        Worker: ManifestServicePort,
    {
        Support::from(PhantomData::<(PackageDepsReader, _)>)
    }

    fn workspace_member<Worker>(
        &self,
    ) -> Support<ManifestReader<WorkspaceMember, Self::Derived, Worker>>
    where
        Worker: ManifestServicePort,
    {
        Support::from(PhantomData::<(WorkspaceMembersReader, _)>)
    }

    fn source_dependency<Worker>(
        &self,
    ) -> Support<ManifestReader<SourceDependency, Self::Derived, Worker>>
    where
        Worker: ManifestServicePort,
    {
        Support::from(AbsenceCause::NoManifests)
    }

    fn analyzed_source<Worker>(
        &self,
    ) -> Support<ManifestReader<AnalyzedSource, Self::Derived, Worker>>
    where
        Worker: ManifestServicePort,
    {
        Support::from(AbsenceCause::NoManifests)
    }

    fn file_package<Worker>(&self) -> Support<ManifestReader<FilePackage, Self::Derived, Worker>>
    where
        Worker: ManifestServicePort,
    {
        Support::from(AbsenceCause::NoManifests)
    }

    fn module_identity<Worker>(
        &self,
    ) -> Support<ManifestReader<ModuleIdentity, Self::Derived, Worker>>
    where
        Worker: ManifestServicePort,
    {
        Support::from(AbsenceCause::NoManifests)
    }

    fn project_namespace_membership<Worker>(
        &self,
    ) -> Support<ManifestReader<ProjectNamespaceMembership, Self::Derived, Worker>>
    where
        Worker: ManifestServicePort,
    {
        Support::from(AbsenceCause::NoManifests)
    }

    fn manifest_diagnostic<Worker>(
        &self,
    ) -> Support<ManifestReader<ManifestDiagnostic, Self::Derived, Worker>>
    where
        Worker: ManifestServicePort,
    {
        Support::from(AbsenceCause::NoManifests)
    }
}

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
        impl Rows<::ryo_relations::catalog::schema::$row> for ProjectRowCounter {
            fn write(&mut self, _row: ::ryo_relations::catalog::schema::$row) {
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

impl Rows<AnalyzedSourceRow> for ProjectRowCounter {
    fn write(&mut self, row: AnalyzedSourceRow) {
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

/// Compose one registered language around the selected project provider.
pub(crate) fn binding<P>(
    kit: &RecordingKit,
    name: &'static str,
    operation: OperationId,
    project: P,
) -> Result<impl LanguagePortServicePort + use<P>, ReplayError>
where
    P: ProjectUseCase + 'static,
{
    let kit = kit.at_point(operation.into());
    let dictionaries = crate::fixture_symbols::new(kit.clone());
    let connection=ryo_language::link!(
            name,walk:ConnFactory(kit.clone(),dictionaries.clone()),
            project:project,dictionaries:dictionaries.clone(),cells:crate::connection_builder::cells(),
            catalog:crate::fixture_terms::catalog(kit.clone()),description:crate::numbering::description(kit.clone()),instruments:kit.clone(),
            register:&mut ryo_language::walk::concepts::registrar::factory::new(
                ryo_language::author::concepts::token_words::factory::new(author_fixture::table(),Off),crate::fixture_trees::new(kit.clone()),kit.clone()),
        ).map_err(|error|ReplayError::new(error.to_string()))?;
    let registry = languages::factory::new(
        Languages(vec![connection]),
        vocabulary::factory::new(kit.clone()),
        kit.clone(),
    );
    Ok(language_port::factory::new(
        registry,
        project_rows::factory::new(kit.clone()),
        kit,
    ))
}
