//! Replay and synthetic growth workloads for `project`.

use super::author::{FixtureManifest, LanguageFixture, check_operation_count, decode_capture};
use divan::Bencher;
use instrumentation::{Instruments, Off};
use ryo_language::author::service::AuthorService;
use ryo_language::project::interface::ProjectUseCase;
use ryo_language::{
    AbsenceCause, ByteSlice, Bytes, Coverage, DependencyKind, DependencyOrigin, FileId, FilePath,
    Flag, GivenProjectInventory, LinkedProject, ManifestDispatcher, ManifestFile, ManifestInput,
    ManifestItem as _, ManifestName, ManifestReader, ManifestRoute, ManifestText, Missing, NO_FILE,
    NO_SYMBOL, NameText, ObservedEntries, Optionality, PackageDependency, PackageDependencyRow,
    PrimaryFileRole, ProjectEngine as _, ProjectEntries, ProjectError, ProjectFileRows,
    ProjectRequest, ProjectSearchScope, Refused, Relation, ReportText, Repository, Resolved,
    RootPath, RowWriter, Rows, SourcePath, Support, SymbolTable as _, Symbols, ToolMessage,
    WorkspaceMember, WorkspaceMemberRow, absent, reads_manifests,
};
use ryo_replay::{Capture, OperationId, OracleChecks, Preparation, ReplayCase, ReplayError};
use std::hint::black_box;

/// Manifest basenames recognized across the four corpora.
static MANIFEST_NAMES: &[ManifestName] = &[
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
struct DerivedProject {
    /// Workspace member pairs read by `WorkspaceMembersReader`.
    members: Vec<DerivedMember>,
    /// Package dependencies read by `PackageDepsReader`.
    dependencies: Vec<DerivedDependency>,
}

/// Manifest reader for `WorkspaceMember` declared via `ryo_language::reads!`.
struct WorkspaceMembersReader;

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
                target: value(NO_FILE),
                binding: value(dep_sym),
                package: value(dep_sym),
                kind: value(DependencyKind::Normal),
                condition: value(NO_SYMBOL),
                optional: value(Optionality::Required),
                origin: value(DependencyOrigin::Registry),
                requirement: value(NO_SYMBOL),
                exact: value(Flag::Lowered),
                branch: value(NO_SYMBOL),
                tag: value(NO_SYMBOL),
                revision: value(NO_SYMBOL),
                interpreter: value(NO_SYMBOL),
                catalog: value(NO_SYMBOL),
                replacement: value(NO_SYMBOL),
            }
        }
    }
}

/// Benchmark `ProjectUseCase` resolving corpus manifest inventories and per-file project rows.
struct BenchProject {
    /// Corpus manifest records.
    manifests: Vec<FixtureManifest>,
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

    fn project_entries(&self, request: &ProjectRequest<'_>, out: &mut ProjectEntries) {
        for manifest in request.manifests {
            out.0.push(manifest.path.clone());
        }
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

    fn package_dependency(&self) -> Support<ManifestReader<PackageDependency, Self::Derived>> {
        reads_manifests::<PackageDepsReader>()
    }

    fn workspace_member(&self) -> Support<ManifestReader<WorkspaceMember, Self::Derived>> {
        reads_manifests::<WorkspaceMembersReader>()
    }

    fn source_dependency(
        &self,
    ) -> Support<ManifestReader<ryo_language::SourceDependency, Self::Derived>> {
        absent(AbsenceCause::NoManifests)
    }

    fn analyzed_source(
        &self,
    ) -> Support<ManifestReader<ryo_language::AnalyzedSource, Self::Derived>> {
        absent(AbsenceCause::NoManifests)
    }

    fn file_package(&self) -> Support<ManifestReader<ryo_language::FilePackage, Self::Derived>> {
        absent(AbsenceCause::NoManifests)
    }

    fn module_identity(
        &self,
    ) -> Support<ManifestReader<ryo_language::ModuleIdentity, Self::Derived>> {
        absent(AbsenceCause::NoManifests)
    }

    fn project_namespace_membership(
        &self,
    ) -> Support<ManifestReader<ryo_language::ProjectNamespaceMembership, Self::Derived>> {
        absent(AbsenceCause::NoManifests)
    }

    fn manifest_diagnostic(
        &self,
    ) -> Support<ManifestReader<ryo_language::ManifestDiagnostic, Self::Derived>> {
        absent(AbsenceCause::NoManifests)
    }
}

/// Counting `RowWriter` verifying exact `WorkspaceMemberRow` and `PackageDependencyRow` emissions.
#[derive(Default)]
struct ProjectRowCounter {
    /// Total `workspace-member` rows observed.
    workspace_rows: u64,
    /// Total `package-dependency` rows observed.
    dep_rows: u64,
}

/// Generates no-op `Rows` impls for every catalog relation except `workspace_member` and `package_dependency`.
macro_rules! project_sink_arm {
    (workspace_member $($rest:tt)*) => {};
    (package_dependency $($rest:tt)*) => {};
    ($module:ident item $item:ident, row { $( #[$doc:meta] )* $row:ident }, $($rest:tt)*) => {
        impl Rows<::ryo_relations::$module::$row> for ProjectRowCounter {
            fn write(&mut self, _row: ::ryo_relations::$module::$row) {}
            fn partial(&mut self, _report: ReportText<'_>, _missing: Missing) {}
            fn partial_at(&mut self, _file: FileId, _report: ReportText<'_>, _missing: Missing) {}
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

impl Rows<WorkspaceMemberRow> for ProjectRowCounter {
    fn write(&mut self, _row: WorkspaceMemberRow) {
        self.workspace_rows = self.workspace_rows.saturating_add(1_u64);
    }

    fn partial(&mut self, _report: ReportText<'_>, _missing: Missing) {}

    fn partial_at(&mut self, _file: FileId, _report: ReportText<'_>, _missing: Missing) {}
}

impl Rows<PackageDependencyRow> for ProjectRowCounter {
    fn write(&mut self, _row: PackageDependencyRow) {
        self.dep_rows = self.dep_rows.saturating_add(1_u64);
    }

    fn partial(&mut self, _report: ReportText<'_>, _missing: Missing) {}

    fn partial_at(&mut self, _file: FileId, _report: ReportText<'_>, _missing: Missing) {}
}

/// Observed totals from one `ProjectReplay` run.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct ProjectObserved {
    /// Total candidate entries returned by `project_entries` + `file_entries`.
    entries: u64,
    /// Total `workspace-member` rows emitted by `LinkedProject::project`.
    workspace_rows: u64,
    /// Total `package-dependency` rows emitted by `LinkedProject::project`.
    dep_rows: u64,
    /// Total per-file project rows drained via `ProjectFileRows::drain_into`.
    file_rows: u64,
    /// Total refused manifests reported by `LinkedProject::project`.
    refused: u64,
    /// Coverage checks passing on `LinkedProject`.
    coverage_ok: bool,
}

/// Owned backing storage for a borrowed `ProjectRequest<'_>` in benchmarks.
struct OwnedRequest {
    /// Repository root directory.
    root: RootPath,
    /// Repository source mode.
    repository: Repository,
    /// Declared search scope.
    search_scope: ProjectSearchScope,
    /// Host-supplied repository inventory.
    given_inventory: GivenProjectInventory,
    /// Observed candidate entries.
    observed_entries: ObservedEntries,
    /// Manifest files supplied to the project reader.
    manifests: Vec<ManifestFile>,
    /// Files listed in the run.
    files: Vec<FilePath>,
    /// Requested project relations.
    wanted: Vec<Relation>,
}

impl OwnedRequest {
    /// Borrows this owned backing storage as a zero-clone `ProjectRequest<'_>`.
    fn as_request(&self) -> ProjectRequest<'_> {
        ProjectRequest {
            root: &self.root,
            repository: self.repository,
            search_scope: &self.search_scope,
            given_inventory: &self.given_inventory,
            observed_entries: &self.observed_entries,
            manifests: &self.manifests,
            files: &self.files,
            notes: &[],
            wanted: &self.wanted,
        }
    }
}

/// Prepared state for one `ProjectReplay` iteration.
pub(crate) struct ProjectPrepared<I>
where
    I: Instruments,
{
    /// Configured `LinkedProject` bound to the replay's measuring kit.
    engine: LinkedProject<BenchProject, I>,
    /// Pre-built repository project request storage.
    request: OwnedRequest,
    /// Number of manifests in the fixture.
    manifest_count: usize,
}

/// Builds an `OwnedRequest` from decoded corpus manifests and files.
fn build_request(manifests: &[FixtureManifest], files: &[FilePath]) -> OwnedRequest {
    OwnedRequest {
        root: RootPath::from("/repo".to_owned()),
        repository: Repository::Given,
        search_scope: ProjectSearchScope::Undeclared,
        given_inventory: GivenProjectInventory::default(),
        observed_entries: ObservedEntries::default(),
        manifests: manifests
            .iter()
            .map(|manifest| ManifestFile {
                path: FilePath::from(manifest.path.clone()),
                text: ManifestText::from(String::new()),
            })
            .collect(),
        files: files.to_vec(),
        wanted: vec![Relation::WorkspaceMember, Relation::PackageDependency],
    }
}

/// Replay `ProjectUseCase` + `LinkedProject` manifest reads, entries, and `file_rows` across all four corpora.
pub(crate) struct ProjectReplay;

impl<I: Instruments> ReplayCase<I> for ProjectReplay {
    const OPERATION: OperationId = OperationId::new("language.project.resolve_manifests");
    type Prepared = ProjectPrepared<I>;
    type Expected = ProjectObserved;
    type Output<'a> = ProjectObserved;

    fn prepare(
        capture: &Capture,
        kit: I,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let fixture: LanguageFixture = decode_capture(capture)?;
        check_operation_count(
            capture,
            <Self as ReplayCase<I>>::OPERATION,
            fixture.manifests.len(),
        )?;
        let (entries, workspace_rows, dep_rows, file_rows, refused) = fixture.expected.project();
        let expected = ProjectObserved {
            entries,
            workspace_rows,
            dep_rows,
            file_rows,
            refused,
            coverage_ok: true,
        };
        let files: Vec<FilePath> = fixture
            .files
            .iter()
            .map(|file| FilePath::from(file.path.clone()))
            .collect();
        let request = build_request(&fixture.manifests, &files);
        let manifest_count = fixture.manifests.len();
        let project = BenchProject {
            manifests: fixture.manifests,
        };
        // Check the item route independently of the measured SDK dispatch.
        let request_view = request.as_request();
        let resolved = project
            .resolve(&request_view)
            .map_err(|error| ReplayError::new(format!("{error:?}")))?;
        let input = ManifestInput {
            request: &request_view,
            derived: &resolved.derived,
        };
        let mut counter = ProjectRowCounter::default();
        ManifestRoute::<WorkspaceMembersReader, _, _>::emit(
            &ManifestDispatcher::new(Off),
            &WorkspaceMembersReader::READER,
            |item| {
                (item.read)(&input, &mut Symbols::default(), &mut counter);
            },
        );
        if counter.workspace_rows != workspace_rows {
            return Err(ReplayError::new(
                "workspace reader disagrees with captured member count",
            ));
        }
        let engine = LinkedProject::new(project, kit);
        Ok(Preparation {
            prepared: ProjectPrepared {
                engine,
                request,
                manifest_count,
            },
            expected,
        })
    }

    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        let coverage_ok = state.engine.manifest_names() == MANIFEST_NAMES
            && state.engine.coverage(Relation::WorkspaceMember) == Coverage::Answers
            && state.engine.coverage(Relation::PackageDependency) == Coverage::Answers
            && state.engine.coverage(Relation::SourceDependency)
                == Coverage::Absent(AbsenceCause::NoManifests)
            && state.engine.coverage(Relation::Function) == Coverage::Elsewhere;

        let request = state.request.as_request();
        let mut entries = ProjectEntries::default();
        state.engine.project_entries(&request, &mut entries);
        let empty_bytes = Bytes::default();
        for idx in 0_usize..state.manifest_count {
            let file_id = FileId::from(u32::try_from(idx).unwrap_or(u32::MAX));
            state
                .engine
                .file_entries(&request, file_id, &empty_bytes, &mut entries);
        }

        let mut symbols = Symbols::default();
        let mut sink = ProjectRowCounter::default();
        let refused = match state.engine.project(&request, &mut symbols, &mut sink) {
            Ok(resolved) => u64::try_from(resolved.refused.len()).unwrap_or(u64::MAX),
            Err(_) => u64::MAX,
        };

        let mut file_sink = ProjectRowCounter::default();
        assert_eq!(
            state.engine.per_file_support(),
            ryo_language::PerFileSupport::Supported,
            "bench project engine declares per-file support"
        );
        assert_eq!(
            state.engine.per_file_relations(),
            &[Relation::WorkspaceMember],
            "bench project engine declares WorkspaceMember per-file"
        );
        let observed_entries = ObservedEntries::default();
        let mut buffer = ProjectFileRows::new();
        for idx in 0_usize..state.manifest_count {
            let file_id = FileId::from(u32::try_from(idx).unwrap_or(u32::MAX));
            let _outcome = state.engine.file_rows(
                &request,
                file_id,
                &empty_bytes,
                &observed_entries,
                &mut symbols,
                &mut buffer,
            );
            buffer.drain_into(&mut file_sink);
        }

        ProjectObserved {
            entries: u64::try_from(entries.0.len()).unwrap_or(u64::MAX),
            workspace_rows: sink.workspace_rows,
            dep_rows: sink.dep_rows,
            file_rows: file_sink.workspace_rows,
            refused,
            coverage_ok,
        }
    }

    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        checks.check(
            "entries",
            (actual.entries == expected.entries)
                .then_some(())
                .ok_or_else(|| {
                    ReplayError::new(format!(
                        "project entries mismatch: expected {}, observed {}",
                        expected.entries, actual.entries
                    ))
                }),
        );
        checks.check(
            "workspace-rows",
            (actual.workspace_rows == expected.workspace_rows)
                .then_some(())
                .ok_or_else(|| {
                    ReplayError::new(format!(
                        "project workspace_rows mismatch: expected {}, observed {}",
                        expected.workspace_rows, actual.workspace_rows
                    ))
                }),
        );
        checks.check(
            "dep-rows",
            (actual.dep_rows == expected.dep_rows)
                .then_some(())
                .ok_or_else(|| {
                    ReplayError::new(format!(
                        "project dep_rows mismatch: expected {}, observed {}",
                        expected.dep_rows, actual.dep_rows
                    ))
                }),
        );
        checks.check(
            "file-rows",
            (actual.file_rows == expected.file_rows)
                .then_some(())
                .ok_or_else(|| {
                    ReplayError::new(format!(
                        "project file_rows mismatch: expected {}, observed {}",
                        expected.file_rows, actual.file_rows
                    ))
                }),
        );
        checks.check(
            "refused",
            (actual.refused == expected.refused)
                .then_some(())
                .ok_or_else(|| {
                    ReplayError::new(format!(
                        "project refused mismatch: expected {}, observed {}",
                        expected.refused, actual.refused
                    ))
                }),
        );
        checks.check(
            "coverage",
            (actual.coverage_ok == expected.coverage_ok)
                .then_some(())
                .ok_or_else(|| ReplayError::new("project coverage checks differed")),
        );
    }
}

/// Divan growth workload timing `LinkedProject` manifest reads (`reads!`), entries, and `file_rows`
/// across `count` workspace manifests.
pub(crate) fn resolve_manifests(bencher: Bencher<'_, '_>, count: u32) {
    let manifest_count = usize::try_from(count).unwrap_or(usize::MAX);
    let mut manifests = Vec::with_capacity(manifest_count);
    let mut files = Vec::with_capacity(manifest_count);
    for idx in 0_u32..count {
        let path = format!("crates/pkg_{idx:04}/Cargo.toml");
        files.push(FilePath::from(path.clone()));
        manifests.push(FixtureManifest {
            path,
            workspace_file: idx,
            member_files: vec![idx, idx.saturating_add(1_u32)],
            dependencies: vec![format!("dep_{idx:04}"), "core_runtime".to_owned()],
            refused: false,
        });
    }
    let owned_request = build_request(&manifests, &files);
    let request = owned_request.as_request();
    let engine = LinkedProject::new(BenchProject { manifests }, Off);
    let empty_bytes = Bytes::default();
    let observed_entries = ObservedEntries::default();

    bencher.bench_local(|| {
        let mut entries = ProjectEntries::default();
        engine.project_entries(&request, &mut entries);
        let mut symbols = Symbols::default();
        let mut sink = ProjectRowCounter::default();
        let _resolved = engine.project(&request, &mut symbols, &mut sink);
        let mut file_sink = ProjectRowCounter::default();
        let mut buffer = ProjectFileRows::new();
        for idx in 0_u32..count {
            let file_id = FileId::from(idx);
            let _outcome = engine.file_rows(
                &request,
                file_id,
                &empty_bytes,
                &observed_entries,
                &mut symbols,
                &mut buffer,
            );
            buffer.drain_into(&mut file_sink);
        }
        let _observed = black_box((
            entries.0.len(),
            sink.workspace_rows,
            sink.dep_rows,
            file_sink.workspace_rows,
        ));
    });
}
