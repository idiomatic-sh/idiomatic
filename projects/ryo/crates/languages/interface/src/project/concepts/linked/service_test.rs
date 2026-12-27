//! Unit tests for `LinkedProject` and `ProjectEngine`.
use crate::author::concepts::symbol_table;
use crate::author::concepts::symbol_table::types::Symbols;
use crate::author::types::EntryObservation;
use crate::author::types::{
    Bytes, FilePath, GivenProjectInventory, ManifestName, ObservedEntries, PrimaryFileRole,
    ProjectEntries, ProjectSearchScope, Repository, RootPath, SourcePath, ToolMessage,
};
use crate::author::types_test::fixture_terms;
use crate::connection::concepts::manifest::interface::{ManifestReader, ManifestServicePort};
use crate::connection::concepts::manifest::types::{
    PerFileSupport, ProjectRequest, Refused, Resolved, Support,
};
use crate::connection::concepts::project_rows::types::Delivery;
use crate::connection::concepts::project_rows::types::ProjectFileRows;
use crate::connection::errors::ProjectError;
use crate::connection::types::Coverage;
use crate::project::concepts::linked::interface::LinkedServicePort as ProjectEngine;
use crate::project::concepts::linked::interface::ManifestPlan;
use crate::project::concepts::linked::types::RegisteredManifest;
use crate::project::concepts::project_entry::interface::{ManifestModel, ProjectEntrySource};
use crate::project::concepts::provider::interface::PerFileHandle;
use crate::project::concepts::provider::interface::PerFileServicePort as PerFileProject;
use crate::project::concepts::provider::interface::ProviderServicePort as ProjectUseCase;
use crate::project::concepts::provider::types::NoPerFileReader;
use core::marker::PhantomData;
use instrumentation::recording::Recorder;
use instrumentation::{Instruments, MeasurementCount, Off, OutcomeName, PointName};
use ryo_relations::catalog::schema::{WorkspaceMember, WorkspaceMemberRow};
use ryo_relations::catalog::types::Relation;
use ryo_relations::cells::types::FileId;
use ryo_relations::row_writer::types::{Missing, ReportText, RowKind};
use ryo_relations::rows::interface::RowsServicePort as Rows;
use ryo_relations::terms::types::AbsenceCause;
use ryo_relations::terms::types::Symbol;
use ryo_table::table::types::NameText;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

#[derive(Clone, Copy)]
struct MemberPair {
    workspace: FileId,
    package: FileId,
}

#[derive(Clone, Default)]
struct MemberPairs(Vec<MemberPair>);

struct MembersReader;

crate::reads! {
    MembersReader => WorkspaceMember, manifests(MemberPairs) |input, symbols, kit, worker|
    model pairs: &[MemberPair] = (kit.measure(
        instrumentation::point_literal(b"test.members.model"),
        || ManifestModel::Present(input.derived.0.as_slice())
    )) {
        given label = worker.intern(symbols, NameText::from("member"));
        require label != Symbol::NO_SYMBOL;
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
        out: crate::connection::concepts::project_rows::types::ProjectOutput<'_>,
    ) -> Result<Resolved, ProjectError> {
        Rows::<WorkspaceMemberRow>::write(
            out.rows,
            WorkspaceMemberRow {
                workspace: file,
                package: FileId::from(9_u32),
            },
        );
        Rows::<WorkspaceMemberRow>::partial_at(
            out.rows,
            file,
            ReportText::from("unlisted sibling"),
            Missing::Kind(RowKind::from("member")),
        );
        Ok(Resolved::empty())
    }
}

macro_rules! absent_readers {
    ($($method:ident => $relation:path),* $(,)?) => {
        $(fn $method<Worker>(&self) -> Support<ManifestReader<$relation, Self::Derived, Worker>> where Worker: ManifestServicePort {
            Support::from(AbsenceCause::NoManifests)
        })*
    };
}

impl ProjectUseCase for MockProjectUseCase {
    type Derived = MemberPairs;
    type PerFile = NoPerFileReader;

    fn receipt<'a>(&'a self, observed: &'a ObservedEntries) -> &'a [EntryObservation] {
        observed.as_ref()
    }

    fn per_file(&self) -> PerFileHandle<'_, Self::PerFile> {
        PerFileHandle::Unsupported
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

    fn entry_source(&self) -> ProjectEntrySource<'_, Self> {
        ProjectEntrySource::Absent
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
                observed_entries: request.observed_entries.as_ref().to_vec(),
                derived: MemberPairs(pairs.clone()),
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
        Worker: ManifestServicePort,
    {
        Support::from(PhantomData::<(MembersReader, _)>)
    }
    absent_readers! {
        package_dependency => ryo_relations::catalog::schema::PackageDependency,
        source_dependency => ryo_relations::catalog::schema::SourceDependency,
        analyzed_source => ryo_relations::catalog::schema::AnalyzedSource,
        file_package => ryo_relations::catalog::schema::FilePackage,
        module_identity => ryo_relations::catalog::schema::ModuleIdentity,
        project_namespace_membership => ryo_relations::catalog::schema::ProjectNamespaceMembership,
        manifest_diagnostic => ryo_relations::catalog::schema::ManifestDiagnostic,
    }
}

impl ProjectUseCase for PerFileMockProjectUseCase {
    type Derived = MemberPairs;
    type PerFile = Self;

    fn receipt<'a>(&'a self, observed: &'a ObservedEntries) -> &'a [EntryObservation] {
        observed.as_ref()
    }

    fn per_file(&self) -> PerFileHandle<'_, Self::PerFile> {
        PerFileHandle::Supported(self)
    }

    fn manifests(&self) -> &'static [ManifestName] {
        &[]
    }

    fn primary_role(&self, _path: SourcePath<'_>) -> PrimaryFileRole {
        PrimaryFileRole::Source
    }

    fn entry_source(&self) -> ProjectEntrySource<'_, Self> {
        ProjectEntrySource::Absent
    }

    fn resolve(
        &self,
        request: &ProjectRequest<'_>,
    ) -> Result<Resolved<Self::Derived>, ProjectError> {
        Ok(Resolved {
            refused: Vec::new(),
            unlisted: Vec::new(),
            consulted: Vec::new(),
            observed_entries: request.observed_entries.as_ref().to_vec(),
            derived: MemberPairs::default(),
        })
    }

    fn workspace_member<Worker>(
        &self,
    ) -> Support<ManifestReader<WorkspaceMember, Self::Derived, Worker>>
    where
        Worker: ManifestServicePort,
    {
        Support::from(PhantomData::<(MembersReader, _)>)
    }
    absent_readers! {
        package_dependency => ryo_relations::catalog::schema::PackageDependency,
        source_dependency => ryo_relations::catalog::schema::SourceDependency,
        analyzed_source => ryo_relations::catalog::schema::AnalyzedSource,
        file_package => ryo_relations::catalog::schema::FilePackage,
        module_identity => ryo_relations::catalog::schema::ModuleIdentity,
        project_namespace_membership => ryo_relations::catalog::schema::ProjectNamespaceMembership,
        manifest_diagnostic => ryo_relations::catalog::schema::ManifestDiagnostic,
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
        impl Rows<::ryo_relations::catalog::schema::$row> for Sink {
            fn write(&mut self, _: ::ryo_relations::catalog::schema::$row) {}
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
            given_inventory: GivenProjectInventory::empty(),
            observed_entries: ObservedEntries::empty(),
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
    let engine = crate::link!(@compose MockProjectUseCase {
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
        },Off,crate::author::types_test::author_fixture::table(),RegisteredManifest);
    check(&engine);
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
    let mut symbols = Symbols::empty();
    let mut rows = ProjectFileRows::empty();
    let mut sink = Sink::default();
    let resolved = engine
        .project(
            &request,
            crate::connection::concepts::project_rows::types::ProjectOutput {
                symbols: &mut symbols,
                rows: &mut rows,
            },
        )
        .expect("resolve succeeds even with empty file list and refused manifest");
    let _delivered = Delivery::from((&mut rows, &mut sink));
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
    let mut symbols = Symbols::empty();
    let mut sink = ProjectFileRows::empty();
    Rows::<WorkspaceMemberRow>::partial(&mut sink, ReportText::from("prior"), Missing::Any);
    let prior = sink.clone();

    let ctx_engine = crate::link!(@compose MockProjectUseCase {
            mode: ProjectMode::FailContext,
        },Off,crate::author::types_test::author_fixture::table(),RegisteredManifest);
    let ctx_err = ctx_engine.project(
        &request,
        crate::connection::concepts::project_rows::types::ProjectOutput {
            symbols: &mut symbols,
            rows: &mut sink,
        },
    );
    assert_eq!(sink, prior);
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

    let man_engine = crate::link!(@compose MockProjectUseCase {
            mode: ProjectMode::FailManifest,
        },Off,crate::author::types_test::author_fixture::table(),RegisteredManifest);
    let man_err = man_engine.project(
        &request,
        crate::connection::concepts::project_rows::types::ProjectOutput {
            symbols: &mut symbols,
            rows: &mut sink,
        },
    );
    assert_eq!(sink, prior);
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

    let mut rows = ProjectFileRows::empty();
    let unsupported = ctx_engine.file_rows(
        &request,
        FileId::from(0_u32),
        &Bytes::empty(),
        &ObservedEntries::empty(),
        crate::connection::concepts::project_rows::types::ProjectOutput {
            symbols: &mut symbols,
            rows: &mut rows,
        },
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
    let kit = Recorder::default();
    let engine = crate::link!(@compose PerFileMockProjectUseCase,kit.clone(),crate::author::types_test::author_fixture::table(),RegisteredManifest);
    assert_eq!(engine.per_file_support(), PerFileSupport::Supported);
    assert_eq!(engine.per_file_relations(), &[Relation::WorkspaceMember]);
    let storage = sample_request();
    let request = storage.as_request();
    let mut entries = ProjectEntries::empty();
    engine.file_entries(&request, FileId::from(3_u32), &Bytes::empty(), &mut entries);
    assert_eq!(
        entries.0,
        vec![FilePath::from("member.cfg".to_owned())],
        "collects file entries"
    );

    let mut symbols = Symbols::empty();
    let mut buffer = ProjectFileRows::empty();
    let result = engine.file_rows(
        &request,
        FileId::from(3_u32),
        &Bytes::empty(),
        &ObservedEntries::empty(),
        crate::connection::concepts::project_rows::types::ProjectOutput {
            symbols: &mut symbols,
            rows: &mut buffer,
        },
    );
    let resolved = result.expect("per-file project rows succeed");
    assert!(resolved.refused.is_empty(), "no manifests refused");

    let mut sink = Sink::default();
    let _delivered = Delivery::from((&mut buffer, &mut sink));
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
        let mut skipped_entries = ProjectEntries::empty();
        engine.file_entries(
            &req,
            FileId::from(3_u32),
            &Bytes::empty(),
            &mut skipped_entries,
        );
        assert_eq!(
            skipped_entries.0.len(),
            0_usize,
            "unrelated wanted must not collect per-file entries"
        );
        let mut skipped_rows = ProjectFileRows::empty();
        let skipped = engine
            .file_rows(
                &req,
                FileId::from(3_u32),
                &Bytes::empty(),
                &ObservedEntries::empty(),
                crate::connection::concepts::project_rows::types::ProjectOutput {
                    symbols: &mut symbols,
                    rows: &mut skipped_rows,
                },
            )
            .expect("unrelated wanted short-circuits cleanly");
        assert_eq!(skipped.refused.len(), 0_usize);
        let mut skipped_sink = Sink::default();
        let _next_delivery = Delivery::from((&mut skipped_rows, &mut skipped_sink));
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
    let engine = crate::link!(@compose MockProjectUseCase {
            mode: ProjectMode::FailManifest,
        },Off,crate::author::types_test::author_fixture::table(),RegisteredManifest);
    assert_eq!(engine.per_file_support(), PerFileSupport::Unsupported);
    assert_eq!(engine.per_file_relations(), &[]);
    for unrelated in [vec![Relation::PackageDependency], Vec::new()] {
        let storage = SampleRequestStorage::new(unrelated);
        let request = storage.as_request();
        let mut symbols = Symbols::empty();
        let mut rows = ProjectFileRows::empty();
        let mut sink = Sink::default();
        let resolved = engine
            .project(
                &request,
                crate::connection::concepts::project_rows::types::ProjectOutput {
                    symbols: &mut symbols,
                    rows: &mut rows,
                },
            )
            .expect("unrelated or empty wanted short-circuits without calling resolve");
        let _delivered = Delivery::from((&mut rows, &mut sink));
        assert_eq!(resolved.refused.len(), 0_usize);
        assert_eq!(sink.members.len(), 0_usize);
        assert_eq!(sink.partials.len(), 0_usize);
    }
}

#[derive(Debug)]
struct MemberPlan;

impl<I: ManifestServicePort> ManifestPlan<MockProjectUseCase, I> for MemberPlan {
    type WorkspaceMember = MembersReader;
    type FilePackage = RegisteredManifest;
    type AnalyzedSource = RegisteredManifest;
    type ManifestDiagnostic = RegisteredManifest;
    type ModuleIdentity = RegisteredManifest;
    type PackageDependency = RegisteredManifest;
    type ProjectNamespaceMembership = RegisteredManifest;
    type SourceDependency = RegisteredManifest;
}

#[derive(Default, Clone)]
struct MemberProbe(Arc<AtomicUsize>, Arc<AtomicUsize>, Arc<AtomicUsize>);

impl Instruments for MemberProbe {
    type Start = ();

    fn measure_leaf<T>(&self, point: PointName, operation: impl FnOnce() -> T) -> T {
        if point
            == PointName::from(
                "ryo_language::author::concepts::symbol_table::service::SymbolTableService.intern_derived",
            )
        {
            let _previous = self.2.fetch_add(1, Ordering::Relaxed);
        }
        operation()
    }

    #[track_caller]
    fn enter(&self, point: PointName) {
        if point == instrumentation::point_literal(b"test.members.model") {
            let _prior = self.1.fetch_add(1, Ordering::Relaxed);
        }
        if point == PointName::from(concat!(module_path!(), "::MembersReader.read")) {
            assert_eq!(
                std::panic::Location::caller().file(),
                file!(),
                "the reader owns its clock"
            );
            let _prior = self.0.fetch_add(1, Ordering::Relaxed);
        }
    }

    fn leave(&self, (): Self::Start, _: &[MeasurementCount]) {}

    fn outcome(&self, _: PointName, _: OutcomeName) {}
}

#[test]
fn typed_plan_opens_one_scope_per_requested_reader_regardless_of_rows() {
    let pair = MemberPair {
        workspace: FileId::from(0_u32),
        package: FileId::from(1_u32),
    };
    let probe = MemberProbe::default();
    let engine = crate::link!(@compose MockProjectUseCase {
            mode: ProjectMode::Resolve(vec![pair, pair], Vec::new()),
        },probe.clone(),crate::author::types_test::author_fixture::table(),MemberPlan);
    let mut symbols = Symbols::empty();
    let mut rows = ProjectFileRows::empty();
    let mut sink = Sink::default();
    let skipped = SampleRequestStorage::new(vec![Relation::PackageDependency]);
    let _skipped_result = engine
        .project(
            &skipped.as_request(),
            crate::connection::concepts::project_rows::types::ProjectOutput {
                symbols: &mut symbols,
                rows: &mut rows,
            },
        )
        .expect("unsupported request");
    let _delivered = Delivery::from((&mut rows, &mut sink));
    assert_eq!(sink.members.len(), 0);
    assert_eq!(probe.0.load(Ordering::Relaxed), 0);
    let prior = WorkspaceMemberRow {
        workspace: FileId::from(8_u32),
        package: FileId::from(9_u32),
    };
    rows.write(prior);
    let _resolved = engine
        .project(
            &sample_request().as_request(),
            crate::connection::concepts::project_rows::types::ProjectOutput {
                symbols: &mut symbols,
                rows: &mut rows,
            },
        )
        .expect("read members");
    let _next_delivery = Delivery::from((&mut rows, &mut sink));
    assert_eq!(sink.members.len(), 3);
    assert_eq!(sink.members.first(), Some(&prior));
    assert_eq!(probe.0.load(Ordering::Relaxed), 1);
}

#[test]
fn registered_and_typed_manifest_bodies_borrow_their_own_linked_worker() {
    fn run(engine: &impl ProjectEngine) {
        let _result = engine
            .project(
                &sample_request().as_request(),
                crate::connection::concepts::project_rows::types::ProjectOutput {
                    symbols: &mut Symbols::empty(),
                    rows: &mut ProjectFileRows::empty(),
                },
            )
            .expect("empty manifest");
    }
    let typed = MemberProbe::default();
    let registered = MemberProbe::default();
    let project = || MockProjectUseCase {
        mode: ProjectMode::Resolve(Vec::new(), Vec::new()),
    };
    let typed_table = MemberProbe::default();
    let registered_table = MemberProbe::default();
    let first = crate::link!(@compose project(),typed.clone(),symbol_table::factory::new(fixture_terms::new(Off), typed_table.clone()),MemberPlan);
    let second = crate::link!(@compose project(),registered.clone(),symbol_table::factory::new(fixture_terms::new(Off), registered_table.clone()),RegisteredManifest);
    let calls = |probe: &MemberProbe| probe.1.load(Ordering::Relaxed);
    let interns = |probe: &MemberProbe| probe.2.load(Ordering::Relaxed);
    run(&first);
    assert_eq!([calls(&typed), calls(&registered)], [1, 0]);
    assert_eq!([interns(&typed_table), interns(&registered_table)], [1, 0]);
    run(&second);
    assert_eq!([calls(&typed), calls(&registered)], [1, 1]);
    assert_eq!([interns(&typed_table), interns(&registered_table)], [1, 1]);
}

#[test]
fn static_manifest_plan_adds_no_storage_to_the_project_or_reader() {
    let project = || MockProjectUseCase {
        mode: ProjectMode::Resolve(Vec::new(), Vec::new()),
    };
    let typed = crate::link!(@compose project(),MemberProbe::default(),crate::author::types_test::author_fixture::table(),MemberPlan);
    let registered = crate::link!(@compose project(),MemberProbe::default(),crate::author::types_test::author_fixture::table(),RegisteredManifest);
    assert_eq!(size_of_val(&typed), size_of_val(&registered));
    assert_eq!(
        size_of_val(&crate::project::concepts::project_entry::factory::new(
            MemberProbe::default()
        )),
        size_of::<MemberProbe>()
    );
    assert_eq!(
        size_of_val(
            &crate::link!(@compose project(),Off,crate::author::types_test::author_fixture::table(),MemberPlan)
        ),
        size_of::<MockProjectUseCase>()
    );
    assert_eq!(
        size_of_val(
            &crate::link!(@compose project(),Off,crate::author::types_test::author_fixture::table(),RegisteredManifest)
        ),
        size_of::<MockProjectUseCase>()
    );
    assert_eq!(
        size_of::<ManifestReader<WorkspaceMember, Vec<MemberPair>, Off>>(),
        size_of::<usize>()
    );
}

fn check(engine: &impl ProjectEngine) {
    assert_eq!(
        engine.coverage(Relation::WorkspaceMember),
        Coverage::Answers
    );
}
