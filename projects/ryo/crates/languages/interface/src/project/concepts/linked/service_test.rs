//! Unit tests for `LinkedProject` and `ProjectEngine`.

use crate::LinkedProject;
use crate::PerFileProject;
use crate::author::concepts::symbol_table::types::Symbols;
use crate::author::types::{
    Bytes, FilePath, GivenProjectInventory, ManifestName, ObservedEntries, PrimaryFileRole,
    ProjectEntries, ProjectSearchScope, Repository, RootPath, SourcePath, ToolMessage,
};
use crate::connection::concepts::manifest::interface::ProjectEngine;
use crate::connection::concepts::manifest::types::{
    ManifestReader, PerFileSupport, ProjectRequest, Refused, Resolved, Support,
};
use crate::connection::concepts::project_rows::interface::ProjectRows as _;
use crate::connection::concepts::project_rows::types::ProjectFileRows;
use crate::connection::errors::ProjectError;
use crate::connection::types::Coverage;
use crate::project::interface::ProjectUseCase;
use instrumentation::Off;
use ryo_relations::workspace_member::{WorkspaceMember, WorkspaceMemberRow};
use ryo_relations::{
    AbsenceCause, FileId, Missing, Relation, ReportText, RowKind, RowWriter, Rows,
};

#[derive(Clone, Copy)]
struct MemberPair {
    workspace: FileId,
    package: FileId,
}

struct MembersReader;

crate::reads! {
    MembersReader => WorkspaceMember, manifests(Vec<MemberPair>) |input, _symbols, worker|
    model pairs: &[MemberPair] = (worker.measure(
        instrumentation::point_literal(b"test.members.model"),
        || Some(input.derived.as_slice())
    )) {
        each (pairs.iter().copied()) as pair {
            row {
                workspace: value(pair.workspace),
                package: value(pair.package),
            }
        }
    }
}

enum ProjectMode {
    Resolve(Vec<MemberPair>, Vec<Refused>),
    FailContext,
    FailManifest,
}

struct MockProjectUseCase {
    mode: ProjectMode,
}

struct PerFileMockProjectUseCase;

impl PerFileProject for PerFileMockProjectUseCase {
    const SUPPORT: PerFileSupport = PerFileSupport::Supported;
    const RELATIONS: &'static [Relation] = &[Relation::WorkspaceMember];

    fn file_entries(
        &self,
        _request: &ProjectRequest<'_>,
        _file: FileId,
        _bytes: &Bytes,
        out: &mut ProjectEntries,
    ) {
        out.0.push(FilePath::from("member.cfg".to_owned()));
    }

    fn file_rows(
        &self,
        _request: &ProjectRequest<'_>,
        file: FileId,
        _bytes: &Bytes,
        _observed: &ObservedEntries,
        _symbols: &mut Symbols,
        rows: &mut impl RowWriter,
    ) -> Result<Resolved, ProjectError> {
        Rows::<WorkspaceMemberRow>::write(
            rows,
            WorkspaceMemberRow {
                workspace: file,
                package: FileId::from(9_u32),
            },
        );
        Rows::<WorkspaceMemberRow>::partial_at(
            rows,
            file,
            ReportText::from("unlisted sibling"),
            Missing::Kind(RowKind::from("member")),
        );
        Ok(Resolved::default())
    }
}

macro_rules! absent_readers {
    ($($method:ident => $relation:path),* $(,)?) => {
        $(fn $method<Worker>(&self) -> Support<ManifestReader<$relation, Self::Derived, Worker>> where Worker: instrumentation::Instruments {
            Support::absent(AbsenceCause::NoManifests)
        })*
    };
}

impl ProjectUseCase for MockProjectUseCase {
    type Worker<Kit: instrumentation::Instruments> = Kit;
    type Derived = Vec<MemberPair>;
    type PerFile = crate::NoPerFileProject;

    fn per_file(&self) -> crate::PerFileHandle<'_, Self::PerFile> {
        crate::PerFileHandle::Unsupported
    }

    fn manifests(&self) -> &'static [ManifestName] {
        static NAMES: &[ManifestName] = &[ManifestName::literal(b"pkg.cfg")];
        NAMES
    }

    fn primary_role(&self, path: SourcePath<'_>) -> PrimaryFileRole {
        if path.as_ref().ends_with("pkg.cfg") {
            PrimaryFileRole::Configuration
        } else {
            PrimaryFileRole::Source
        }
    }

    fn entry_source(&self) -> crate::ProjectEntrySource<'_, Self> {
        crate::ProjectEntrySource::Absent
    }

    fn resolve(
        &self,
        request: &ProjectRequest<'_>,
    ) -> Result<Resolved<Self::Derived>, ProjectError> {
        match &self.mode {
            ProjectMode::Resolve(pairs, refused) => Ok(Resolved {
                refused: refused.clone(),
                unlisted: Vec::new(),
                consulted: Vec::new(),
                observed_entries: request.observed_entries.as_slice().to_vec(),
                derived: pairs.clone(),
            }),
            ProjectMode::FailContext => Err(ProjectError::Context {
                reason: ToolMessage::from("missing root".to_owned()),
            }),
            ProjectMode::FailManifest => Err(ProjectError::Manifest {
                reason: ToolMessage::from("corrupt manifest".to_owned()),
            }),
        }
    }

    fn workspace_member<Worker>(
        &self,
    ) -> Support<ManifestReader<WorkspaceMember, Self::Derived, Worker>>
    where
        Worker: instrumentation::Instruments,
    {
        Support::from_item::<MembersReader>()
    }
    absent_readers! {
        package_dependency => ryo_relations::package_dependency::PackageDependency,
        source_dependency => ryo_relations::source_dependency::SourceDependency,
        analyzed_source => ryo_relations::analyzed_source::AnalyzedSource,
        file_package => ryo_relations::file_package::FilePackage,
        module_identity => ryo_relations::module_identity::ModuleIdentity,
        project_namespace_membership => ryo_relations::project_namespace_membership::ProjectNamespaceMembership,
        manifest_diagnostic => ryo_relations::manifest_diagnostic::ManifestDiagnostic,
    }
}

impl ProjectUseCase for PerFileMockProjectUseCase {
    type Worker<Kit: instrumentation::Instruments> = Kit;
    type Derived = Vec<MemberPair>;
    type PerFile = Self;

    fn per_file(&self) -> crate::PerFileHandle<'_, Self::PerFile> {
        crate::PerFileHandle::Supported(self)
    }

    fn manifests(&self) -> &'static [ManifestName] {
        &[]
    }

    fn primary_role(&self, _path: SourcePath<'_>) -> PrimaryFileRole {
        PrimaryFileRole::Source
    }

    fn entry_source(&self) -> crate::ProjectEntrySource<'_, Self> {
        crate::ProjectEntrySource::Absent
    }

    fn resolve(
        &self,
        request: &ProjectRequest<'_>,
    ) -> Result<Resolved<Self::Derived>, ProjectError> {
        Ok(Resolved {
            observed_entries: request.observed_entries.as_slice().to_vec(),
            ..Resolved::default()
        })
    }

    fn workspace_member<Worker>(
        &self,
    ) -> Support<ManifestReader<WorkspaceMember, Self::Derived, Worker>>
    where
        Worker: instrumentation::Instruments,
    {
        Support::from_item::<MembersReader>()
    }
    absent_readers! {
        package_dependency => ryo_relations::package_dependency::PackageDependency,
        source_dependency => ryo_relations::source_dependency::SourceDependency,
        analyzed_source => ryo_relations::analyzed_source::AnalyzedSource,
        file_package => ryo_relations::file_package::FilePackage,
        module_identity => ryo_relations::module_identity::ModuleIdentity,
        project_namespace_membership => ryo_relations::project_namespace_membership::ProjectNamespaceMembership,
        manifest_diagnostic => ryo_relations::manifest_diagnostic::ManifestDiagnostic,
    }
}

#[derive(Default)]
struct Sink {
    members: Vec<WorkspaceMemberRow>,
    partials: Vec<String>,
}

macro_rules! sink_row_arm {
    (workspace_member $($rest:tt)*) => {};
    ($module:ident item $item:ident, row { $( #[$doc:meta] )* $row:ident }, $($rest:tt)*) => {
        impl Rows<::ryo_relations::$module::$row> for Sink {
            fn write(&mut self, _: ::ryo_relations::$module::$row) {}
            fn partial(&mut self, _: ReportText<'_>, _: Missing) {}
            fn partial_at(&mut self, _: FileId, _: ReportText<'_>, _: Missing) {}
        }
    };
}

macro_rules! sink_rows_except_workspace_member {
    ( $( $group:ident { $( $variant:ident $module:ident $row:ident $column:ident ; )* } )* ) => {
        $( $( ::ryo_relations::$module!(sink_row_arm, $module); )* )*
    };
}

ryo_relations::each_relation!(sink_rows_except_workspace_member);

impl Rows<WorkspaceMemberRow> for Sink {
    fn write(&mut self, row: WorkspaceMemberRow) {
        self.members.push(row);
    }
    fn partial(&mut self, report: ReportText<'_>, _: Missing) {
        self.partials.push(<&str>::from(report).to_owned());
    }
    fn partial_at(&mut self, file: FileId, report: ReportText<'_>, missing: Missing) {
        self.partials.push(format!(
            "{}:{}:{:?}",
            u32::from(file),
            <&str>::from(report),
            missing
        ));
    }
}

struct SampleRequestStorage {
    root: RootPath,
    search_scope: ProjectSearchScope,
    given_inventory: GivenProjectInventory,
    observed_entries: ObservedEntries,
    wanted: Vec<Relation>,
}

impl SampleRequestStorage {
    fn new(wanted: Vec<Relation>) -> Self {
        Self {
            root: RootPath::from("/repo".to_owned()),
            search_scope: ProjectSearchScope::Undeclared,
            given_inventory: GivenProjectInventory::default(),
            observed_entries: ObservedEntries::default(),
            wanted,
        }
    }

    fn as_request(&self) -> ProjectRequest<'_> {
        ProjectRequest {
            root: &self.root,
            repository: Repository::Given,
            search_scope: &self.search_scope,
            given_inventory: &self.given_inventory,
            observed_entries: &self.observed_entries,
            manifests: &[],
            files: &[],
            notes: &[],
            wanted: &self.wanted,
        }
    }
}

fn sample_request() -> SampleRequestStorage {
    SampleRequestStorage::new(vec![Relation::WorkspaceMember])
}

#[test]
fn resolves_empty_files_and_mixed_refusal_with_readable_rows() {
    let engine = crate::link!(@project
        MockProjectUseCase {
            mode: ProjectMode::Resolve(
                vec![MemberPair {
                    workspace: FileId::from(0_u32),
                    package: FileId::from(1_u32),
                }],
                vec![Refused {
                    path: FilePath::from("bad/pkg.cfg".to_owned()),
                    reason: ToolMessage::from("bad syntax".to_owned()),
                }],
            ),
        },
        Off,
    );
    assert_eq!(
        engine.coverage(Relation::WorkspaceMember),
        Coverage::Answers,
        "supported manifest relation answers"
    );
    assert_eq!(
        engine.coverage(Relation::PackageDependency),
        Coverage::Absent(AbsenceCause::NoManifests),
        "absent manifest relation reports cause"
    );
    assert_eq!(
        engine.coverage(Relation::Function),
        Coverage::Elsewhere,
        "syntax relation is Elsewhere"
    );

    let storage = sample_request();
    let request = storage.as_request();
    let mut symbols = Symbols::default();
    let mut sink = Sink::default();
    let resolved = engine
        .project(&request, &mut symbols, &mut sink)
        .expect("resolve succeeds even with empty file list and refused manifest");
    assert_eq!(resolved.refused.len(), 1_usize, "retains refused manifest");
    assert_eq!(
        sink.members.len(),
        1_usize,
        "manifest reader emits row even with empty file list"
    );
}

#[test]
fn propagates_project_errors() {
    let storage = sample_request();
    let request = storage.as_request();
    let mut symbols = Symbols::default();
    let mut sink = Sink::default();

    let ctx_engine = crate::link!(@project MockProjectUseCase {
            mode: ProjectMode::FailContext,
        },
        Off);
    let ctx_err = ctx_engine.project(&request, &mut symbols, &mut sink);
    assert!(
        matches!(
            &ctx_err,
            Err(ProjectError::Context { reason }) if reason.as_ref() == "missing root"
        ),
        "propagates ProjectError::Context"
    );
    assert_eq!(
        ctx_err.err().map(|err| err.to_string()),
        Some("project context: missing root".to_owned()),
        "Context error formats with build 139 text"
    );

    let man_engine = crate::link!(@project MockProjectUseCase {
            mode: ProjectMode::FailManifest,
        },
        Off);
    let man_err = man_engine.project(&request, &mut symbols, &mut sink);
    assert!(
        matches!(
            &man_err,
            Err(ProjectError::Manifest { reason }) if reason.as_ref() == "corrupt manifest"
        ),
        "propagates ProjectError::Manifest"
    );
    assert_eq!(
        man_err.err().map(|err| err.to_string()),
        Some("a manifest does not parse: corrupt manifest".to_owned()),
        "Manifest error formats with build 139 text"
    );

    let mut rows = ProjectFileRows::new();
    let unsupported = ctx_engine.file_rows(
        &request,
        FileId::from(0_u32),
        &Bytes::default(),
        &ObservedEntries::default(),
        &mut symbols,
        &mut rows,
    );
    assert!(
        matches!(unsupported, Err(ProjectError::Unsupported)),
        "propagates ProjectError::Unsupported"
    );
    assert_eq!(
        unsupported.err().map(|err| err.to_string()),
        Some("the language does not read a file's project relations alone".to_owned()),
        "Unsupported error formats with build 139 text"
    );
}

#[test]
fn file_rows_drains_into_row_writer_preserving_partials() {
    let kit = instrumentation::recording::Recorder::default();
    let engine = crate::link!(@project PerFileMockProjectUseCase, kit.clone());
    assert_eq!(engine.per_file_support(), PerFileSupport::Supported);
    assert_eq!(engine.per_file_relations(), &[Relation::WorkspaceMember]);
    let storage = sample_request();
    let request = storage.as_request();
    let mut entries = ProjectEntries::default();
    engine.file_entries(
        &request,
        FileId::from(3_u32),
        &Bytes::default(),
        &mut entries,
    );
    assert_eq!(
        entries.0,
        vec![FilePath::from("member.cfg".to_owned())],
        "collects file entries"
    );

    let mut symbols = Symbols::default();
    let mut buffer = ProjectFileRows::new();
    let result = engine.file_rows(
        &request,
        FileId::from(3_u32),
        &Bytes::default(),
        &ObservedEntries::default(),
        &mut symbols,
        &mut buffer,
    );
    let resolved = result.expect("per-file project rows succeed");
    assert!(resolved.refused.is_empty(), "no manifests refused");

    let mut sink = Sink::default();
    buffer.drain_into(&mut sink);
    assert_eq!(
        sink.members,
        vec![WorkspaceMemberRow {
            workspace: FileId::from(3_u32),
            package: FileId::from(9_u32),
        }],
        "drained rows preserve exact workspace member row"
    );
    assert_eq!(
        sink.partials,
        vec!["3:unlisted sibling:Kind(RowKind(\"member\"))".to_owned()],
        "drained partials preserve file, cause, and missing kind"
    );

    // Unrelated or empty wanted slices must short-circuit before calling PerFileProject.
    for unrelated in [vec![Relation::AnalyzedSource], Vec::new()] {
        let unrelated_storage = SampleRequestStorage::new(unrelated);
        let req = unrelated_storage.as_request();
        let mut skipped_entries = ProjectEntries::default();
        engine.file_entries(
            &req,
            FileId::from(3_u32),
            &Bytes::default(),
            &mut skipped_entries,
        );
        assert_eq!(
            skipped_entries.0.len(),
            0_usize,
            "unrelated wanted must not collect per-file entries"
        );
        let mut skipped_rows = ProjectFileRows::new();
        let skipped = engine
            .file_rows(
                &req,
                FileId::from(3_u32),
                &Bytes::default(),
                &ObservedEntries::default(),
                &mut symbols,
                &mut skipped_rows,
            )
            .expect("unrelated wanted short-circuits cleanly");
        assert_eq!(skipped.refused.len(), 0_usize);
        let mut skipped_sink = Sink::default();
        skipped_rows.drain_into(&mut skipped_sink);
        assert_eq!(
            skipped_sink.members.len(),
            0_usize,
            "unrelated wanted must not emit per-file rows"
        );
        assert_eq!(
            skipped_sink.partials.len(),
            0_usize,
            "unrelated wanted must not emit per-file partials"
        );
    }
    let snapshot = kit.snapshot().expect("all per-file reads completed");
    let points = &snapshot.threads[&std::thread::current().id()].points;
    assert_eq!(points["language.project.file_entries"].calls, 1);
    assert_eq!(points["language.project.file_rows"].calls, 3);
    assert_eq!(points["language.project.file_rows"].outcomes["resolved"], 3);
}

#[test]
fn unrelated_wanted_relations_short_circuit_before_resolve() {
    let engine = crate::link!(@project MockProjectUseCase {
            mode: ProjectMode::FailManifest,
        },
        Off);
    assert_eq!(engine.per_file_support(), PerFileSupport::Unsupported);
    assert_eq!(engine.per_file_relations(), &[]);
    for unrelated in [vec![Relation::PackageDependency], Vec::new()] {
        let storage = SampleRequestStorage::new(unrelated);
        let request = storage.as_request();
        let mut symbols = Symbols::default();
        let mut sink = Sink::default();
        let resolved = engine
            .project(&request, &mut symbols, &mut sink)
            .expect("unrelated or empty wanted short-circuits without calling resolve");
        assert_eq!(resolved.refused.len(), 0_usize);
        assert_eq!(sink.members.len(), 0_usize);
        assert_eq!(sink.partials.len(), 0_usize);
    }
}

struct MemberPlan;

impl crate::ManifestPlan<MockProjectUseCase> for MemberPlan {
    type WorkspaceMember = MembersReader;
    type FilePackage = crate::RegisteredManifest;
    type AnalyzedSource = crate::RegisteredManifest;
    type ManifestDiagnostic = crate::RegisteredManifest;
    type ModuleIdentity = crate::RegisteredManifest;
    type PackageDependency = crate::RegisteredManifest;
    type ProjectNamespaceMembership = crate::RegisteredManifest;
    type SourceDependency = crate::RegisteredManifest;
}

#[derive(Default, Clone)]
struct MemberProbe(
    std::sync::Arc<std::sync::atomic::AtomicUsize>,
    std::sync::Arc<std::sync::atomic::AtomicUsize>,
);

impl instrumentation::Instruments for MemberProbe {
    type Start = ();

    fn enter(&self, point: instrumentation::PointName) {
        if point == instrumentation::point_literal(b"test.members.model") {
            let _prior = self.1.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        }
        if point
            == instrumentation::PointName::from(concat!(module_path!(), "::MembersReader.read"))
        {
            let _prior = self.0.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        }
    }

    fn leave(&self, (): Self::Start, _: &[instrumentation::MeasurementCount]) {}

    fn outcome(&self, _: instrumentation::PointName, _: instrumentation::OutcomeName) {}
}

#[test]
fn typed_plan_opens_one_scope_per_requested_reader_regardless_of_rows() {
    let pair = MemberPair {
        workspace: FileId::from(0_u32),
        package: FileId::from(1_u32),
    };
    let engine = crate::link!(@project MockProjectUseCase {
            mode: ProjectMode::Resolve(vec![pair, pair], Vec::new()),
        },
        MemberProbe::default(),MemberPlan);
    let mut symbols = Symbols::default();
    let mut sink = Sink::default();
    let skipped = SampleRequestStorage::new(vec![Relation::PackageDependency]);
    let _skipped_result = engine
        .project(&skipped.as_request(), &mut symbols, &mut sink)
        .expect("unsupported request");
    assert_eq!(sink.members.len(), 0);
    assert_eq!(
        engine
            .dispatcher
            .instruments
            .0
            .load(std::sync::atomic::Ordering::Relaxed),
        0
    );
    let _resolved = engine
        .project(&sample_request().as_request(), &mut symbols, &mut sink)
        .expect("read members");
    assert_eq!(sink.members.len(), 2);
    assert_eq!(
        engine
            .dispatcher
            .instruments
            .0
            .load(std::sync::atomic::Ordering::Relaxed),
        1
    );
}

#[test]
fn registered_and_typed_manifest_bodies_borrow_their_own_linked_worker() {
    fn run(engine: &impl ProjectEngine) {
        let _result = engine
            .project(
                &sample_request().as_request(),
                &mut Symbols::default(),
                &mut Sink::default(),
            )
            .expect("empty manifest");
    }
    let typed = MemberProbe::default();
    let registered = MemberProbe::default();
    let project = || MockProjectUseCase {
        mode: ProjectMode::Resolve(Vec::new(), Vec::new()),
    };
    let first = crate::link!(@project project(), typed.clone(), MemberPlan);
    let second = crate::link!(@project project(), registered.clone());
    let calls = |probe: &MemberProbe| probe.1.load(std::sync::atomic::Ordering::Relaxed);
    run(&first);
    assert_eq!([calls(&typed), calls(&registered)], [1, 0]);
    run(&second);
    assert_eq!([calls(&typed), calls(&registered)], [1, 1]);
}

#[test]
fn static_manifest_plan_adds_no_storage_to_the_project_or_reader() {
    assert_eq!(
        size_of::<LinkedProject<MockProjectUseCase, MemberProbe, MemberPlan>>(),
        size_of::<LinkedProject<MockProjectUseCase, MemberProbe>>(),
    );
    assert_eq!(
        size_of::<crate::ManifestDispatcher<MemberProbe>>(),
        size_of::<MemberProbe>()
    );
    assert_eq!(
        size_of::<LinkedProject<MockProjectUseCase, Off, MemberPlan>>(),
        size_of::<MockProjectUseCase>()
    );
    assert_eq!(
        size_of::<LinkedProject<MockProjectUseCase, Off>>(),
        size_of::<MockProjectUseCase>()
    );
    assert_eq!(
        size_of::<ManifestReader<WorkspaceMember, Vec<MemberPair>, Off>>(),
        size_of::<usize>()
    );
}

struct RequireAll;

impl crate::connection::concepts::manifest_demand::interface::ManifestDemand for RequireAll {
    fn select(
        &self,
        mut requested: impl Iterator<Item = Coverage>,
    ) -> crate::connection::concepts::manifest::types::WantedMatch {
        use crate::connection::concepts::manifest::types::WantedMatch;
        if requested.next() == Some(Coverage::Answers)
            && requested.all(|answer| answer == Coverage::Answers)
        {
            WantedMatch::Matched
        } else {
            WantedMatch::Unmatched
        }
    }
}

struct AppendFiles(PerFileMockProjectUseCase);

impl crate::ProjectEntryCollector for AppendFiles {
    type Project = PerFileMockProjectUseCase;

    fn provider(&self) -> &Self::Project {
        &self.0
    }

    fn collect(&self, request: &ProjectRequest<'_>, entries: &mut ProjectEntries) {
        entries.0.extend_from_slice(request.files);
    }
}

struct ReverseReceipt;

impl crate::ProjectContext for ReverseReceipt {
    fn entries<'o>(&self, entries: &'o ObservedEntries) -> &'o [crate::EntryObservation] {
        entries.as_slice()
    }
    fn receipt(&self, entries: &ObservedEntries) -> Vec<crate::EntryObservation> {
        self.entries(entries).iter().rev().cloned().collect()
    }
    fn state(&self, entries: &ObservedEntries, path: &FilePath) -> crate::ObservedEntryState {
        self.entries(entries)
            .iter()
            .find(|entry| &entry.path == path)
            .map_or(crate::ObservedEntryState::Unknown, |entry| entry.state)
    }
}

#[test]
fn linked_project_uses_selected_demand_entries_and_receipts() {
    let engine = crate::LinkedProjectService::new(
        AppendFiles(PerFileMockProjectUseCase),
        crate::ManifestDispatcher::new(Off),
        ReverseReceipt,
        RequireAll,
        Off,
    );
    let files = [
        FilePath::from("a".to_owned()),
        FilePath::from("b".to_owned()),
    ];
    let mut storage =
        SampleRequestStorage::new(vec![Relation::WorkspaceMember, Relation::PackageDependency]);
    storage.observed_entries = ObservedEntries::new(
        files
            .iter()
            .map(|path| crate::EntryObservation {
                path: path.clone(),
                state: crate::ObservedEntryState::File,
            })
            .collect(),
    );
    let mut request = storage.as_request();
    request.files = &files;
    let mut paths = ProjectEntries::default();
    engine.project_entries(&request, &mut paths);
    assert!(
        paths.0.is_empty(),
        "mixed coverage fails the all-supported policy"
    );
    let mut symbols = Symbols::default();
    let skipped = engine
        .project(&request, &mut symbols, &mut Sink::default())
        .expect("skipped");
    let receipt = storage
        .observed_entries
        .as_slice()
        .iter()
        .rev()
        .cloned()
        .collect::<Vec<_>>();
    assert_eq!(skipped.observed_entries, receipt);
    request.wanted = &[Relation::PackageDependency];
    let file = engine
        .file_rows(
            &request,
            FileId::from(1_u32),
            &Bytes::default(),
            request.observed_entries,
            &mut symbols,
            &mut ProjectFileRows::new(),
        )
        .expect("no file relations");
    assert_eq!(file.observed_entries, receipt);
    request.wanted = &[Relation::WorkspaceMember];
    engine.project_entries(&request, &mut paths);
    assert_eq!(paths.0, files);
    let resolved = engine
        .project(&request, &mut symbols, &mut Sink::default())
        .expect("supported");
    assert_eq!(
        resolved.observed_entries,
        storage.observed_entries.as_slice()
    );
}
