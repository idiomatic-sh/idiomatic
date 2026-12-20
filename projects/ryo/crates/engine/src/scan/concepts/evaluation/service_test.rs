//! Unit tests for `EvaluationService`, layout population, carry flushing, and lazy-fill refusal propagation.
use super::interface::{EvaluationServicePort, EvaluationSessionServicePort};
use super::service;
use crate::answers::types::{AbsentWord, AnswerPlace, RowKeeping};
use crate::file_visit::interface::{
    FilePreparationServicePort as _, FileVisitServicePort, LanguageGroupsServicePort as _,
};
use crate::file_visit::types::{
    FileDemand, FilePreparation, FrozenScan, GroupKey, GroupPreparation, PreparedGroup,
    ReleaseSchedule, ScanScratch, ScanScratchCore, SharedHostTables, SharedScan,
    UpfrontRelationIndex, VocabularyResources,
};
use crate::host_tables::interface::HostTablesServicePort;
use crate::host_tables::types::HostValue;
use crate::project_tables::interface::{
    FileTablesServicePort, ProjectTablesServicePort, WitnessServicePort,
};
use crate::project_tables::types::{FileTablesRequest, ProjectFileRead, WitnessAvailability};
use crate::scan::concepts::catalog_snapshot::types::CatalogView;
use crate::scan::concepts::crossing_origins::interface::CrossingOriginsServicePort;
use crate::scan::concepts::crossing_origins::types::{
    CarryRestriction, CarryTableOwnership, CrossingLookup, CrossingRegistry, StageCarry,
};
use crate::scan::concepts::fact_access::service_test::RefusingFile as NoFactSource;
use crate::scan::concepts::file_inputs::interface::FileInputsServicePort;
use crate::scan::concepts::file_inputs::types::{RelationSlot, WordSlice};
use crate::scan::concepts::file_relations::interface::FileRelationsServicePort as _;
use crate::scan::concepts::file_relations::types::CatalogSnapshot;
use crate::scan::concepts::outcomes::types::{FrontierScope, QueuedFrontier, QueuedFrontierKind};
use crate::scan::concepts::rule_dispatch::interface::{
    RuleDispatchServicePort, RuleTurnServicePort,
};
use crate::scan::concepts::rule_dispatch::types::{RuleDispatchState, RuleLoopContext};
use crate::scan::concepts::rule_eval::interface::RuleEvalServicePort;
use crate::scan::concepts::rule_eval::types::{LentFile, LentFileLoan};
use crate::scan::concepts::screening_pass::interface::{
    ScreenedFileServicePort as _, ScreeningPassServicePort,
};
use crate::scan::concepts::screening_pass::types::{FileLend, LentWalk, ScreenedFile};
use crate::scan::concepts::{
    catalog_snapshot, crossing_origins, file_inputs, file_relations, rule_eval, screening_pass,
    upfront_fill, word_projection,
};
use crate::scan::errors::{FileRefusal, ProjectRefusal, ScanError};
use crate::scan::service_test;
use crate::scan::service_test::RecordingSink;
use crate::scan::service_test::fake_store::Store;
use crate::scan::types::{
    BindingLayout, BindingPlace, EnabledRule, EnabledRules, ExecutablePermission, FileAnswers,
    FileBytes, FileLanguage, FileRead, JobRules, LanguageWalkSnapshot, ManifestRole, OpenCounters,
    ProjectNotes, RequestPlace, RuleAnswer, RuleOutcome, ScanBinding, ScanFile, ScanInputs,
    ScanLoad, ScanTarget, SelectionNumber, SyntaxGate,
};
use crate::screen::interface::{
    ScreenCleanupServicePort, ScreenFileServicePort, ScreenPreparationServicePort,
    ScreenServicePort as Screen, ScreenSessionServicePort,
};
use crate::screen::types::{ScreenRequirements, ScreenScratch, ScreenTarget, Screens, Verdict};
use instrumentation::recording::Recorder;
use instrumentation::{Instruments, Off};
use rustc_hash::{FxHashMap, FxHashSet};
use ryo_language::author::concepts::symbol_table::types::Symbols;
use ryo_language::author::types::{
    ByteSlice, Bytes, FilePath, ObservedEntries, ObservedEntryState, ProjectSearchScope, RootPath,
    SourcePath, SyntaxCompleteness,
};
use ryo_language::connection::concepts::facts::interface::{
    CatalogFillServicePort, FileFactsServicePort as FactAccess, FileFactsServicePort as FactSource,
    NamedFillServicePort,
};
use ryo_language::connection::concepts::file_project::interface::FileProjectServicePort as FileProject;
use ryo_language::connection::concepts::language_port::types::LanguageNumber;
use ryo_language::connection::concepts::manifest::types::ManifestText;
use ryo_language::connection::concepts::source_words::interface::SourceWordsServicePort;
use ryo_language::connection::concepts::vocabulary::types::FieldNames;
use ryo_language::connection::errors::WalkError;
use ryo_language::connection::types::{
    FactAnswer, FileColumn, FileCompleteness, FileRelation, FileRows, FillCompleteness, FillExtent,
    LanguageNaming, NamedRequest, NoteRequest,
};
use ryo_language::{Demand, RenderOutcome, RenderRequest};
use ryo_operators::prepare::types::{HostedNumber, PreparedProgram, RuleOrdinal};
use ryo_operators::run::interface::RunServicePort;
use ryo_operators::steps::types::PlanNodeId;
use ryo_operators::worker_write::interface::WorkerWriteServicePort as _;
use ryo_plan::lower::types::{BindingNumber, BindingSlice, StepNodes};
use ryo_plan::partition::types::RuleCut;
use ryo_programs::bind::interface::BindServicePort;
use ryo_programs::bind::types::{
    BindEntry, BindRequest, BoundEmit, BoundParts, BoundPrograms, BoundRule, FilledRead, RuleReads,
};
use ryo_programs::load::types::{ProgramParts, Programs};
use ryo_relations::catalog::interface::CatalogServicePort as _;
use ryo_relations::catalog::types::{NameRef, Relation};
use ryo_relations::cells::types::FileId;
use ryo_symbols::intern::interface::InternServicePort;
use ryo_symbols::intern::types::Dictionary;
use ryo_symbols::lookup::interface::LookupServicePort as _;
use ryo_symbols::lookup::types::{FrozenDictionary, TextBytes, TextCount, TextId, TextLookup};
use ryo_table::pack_tables::interface::PackTablesServicePort;
use ryo_table::stored_read::interface::StoredReadServicePort as _;
use ryo_table::table::errors::TableError;
use ryo_table::table::interface::TableServicePort as _;
use ryo_table::table::schema::{ColumnNumber, Shape};
use ryo_table::table::types::{
    ByteSpan, CellKind, CellWord, ColumnName, Count, Offset, RowCount, RowNumber, ShapeColumn,
};
use ryo_table::table_fill::interface::TableFillServicePort as TableFill;
use ryo_table::table_write::interface::TableWriteServicePort as _;
use ryo_table::tables::types::WorkerShare;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;
use ryo_tree::locate::interface::LocateServicePort;
use ryo_tree::tree_events::interface::TreeEventsServicePort as _;
use ryo_tree::tree_read::interface::TreeReadServicePort;
use ryo_tree::tree_read::types::FileColumns;
use ryo_tree::trees::interface::TreesServicePort;
use std::cell::OnceCell;
use std::collections::BTreeMap;
use std::iter::Empty;
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};

type TestStore = Store;

struct EmptyHost;
impl HostTablesServicePort for EmptyHost {
    fn shapes(&self) -> &[Shape] {
        &[]
    }
    fn columns(
        &self,
        _: HostedNumber,
    ) -> Result<impl Iterator<Item = impl ExactSizeIterator<Item = HostValue<'_>>>, FileRefusal>
    {
        Ok(std::iter::empty::<Empty<HostValue<'_>>>())
    }
}

struct Bound<'a, A, T>(&'a A, T);
impl<'a, A, T> From<(&'a A, T)> for Bound<'a, A, T> {
    fn from((owner, target): (&'a A, T)) -> Self {
        Self(owner, target)
    }
}
impl<A, W: TableFill> WitnessServicePort for Bound<'_, A, &mut W> {
    fn witness(
        self,
        _: Relation,
        _: SourcePath<'_>,
        _: FileId,
        _: &mut Dictionary,
    ) -> WitnessAvailability {
        WitnessAvailability::Unavailable
    }
}

struct EmptyProject {
    fail: bool,
}
impl<K: Instruments> ProjectTablesServicePort<K> for EmptyProject {
    fn reads_in_visit(&self) -> NoteRequest {
        NoteRequest::Unwanted
    }
    type Witness<'a, W>
        = Bound<'a, Self, &'a mut W>
    where
        W: TableFill + 'a;
    type File<'a, O, W>
        = Bound<'a, Self, (&'a O, &'a mut [W])>
    where
        O: FileProject + 'a,
        W: TableFill + 'a;
}
impl<O: FileProject, W: TableFill> FileTablesServicePort
    for Bound<'_, EmptyProject, (&O, &mut [W])>
{
    fn file_tables(self, _: FileTablesRequest<'_>) -> Result<ProjectFileRead, FileRefusal> {
        if self.0.fail {
            Err(FileRefusal::Project(ProjectRefusal::from(
                "boom".to_owned(),
            )))
        } else {
            Ok(ProjectFileRead::default())
        }
    }
}

struct CountingProject {
    calls: AtomicUsize,
    malformed: bool,
}

impl<K: Instruments> ProjectTablesServicePort<K> for CountingProject {
    fn reads_in_visit(&self) -> NoteRequest {
        NoteRequest::Unwanted
    }
    type Witness<'a, W>
        = Bound<'a, Self, &'a mut W>
    where
        W: TableFill + 'a;
    type File<'a, O, W>
        = Bound<'a, Self, (&'a O, &'a mut [W])>
    where
        O: FileProject + 'a,
        W: TableFill + 'a;
}
impl<O: FileProject, W: TableFill> FileTablesServicePort
    for Bound<'_, CountingProject, (&O, &mut [W])>
{
    fn file_tables(self, request: FileTablesRequest<'_>) -> Result<ProjectFileRead, FileRefusal> {
        let _prev = self.0.calls.fetch_add(1_usize, Ordering::Relaxed);
        for (&rel, filler) in request.wanted.iter().zip(self.1.1.iter_mut()) {
            if self.0.malformed {
                let mut col = filler.take();
                col.push(CellWord::from(1_u64));
                filler.column(col);
                return Ok(ProjectFileRead {
                    partial: Vec::new(),
                    visit_projects: Count::from(1_usize),
                });
            }
            let col = filler.take();
            for _ in service_test::catalog(Off).kinds(rel) {
                let empty = filler.take();
                filler.column(empty);
            }
            drop(col);
        }
        Ok(ProjectFileRead {
            partial: Vec::new(),
            visit_projects: Count::from(1_usize),
        })
    }
}

struct StubObserve(ProjectSearchScope);
impl FileProject for StubObserve {
    fn entry(&self, _: &Path) -> ObservedEntryState {
        ObservedEntryState::Unknown
    }
    fn entries(&self, _: &[FilePath]) -> ObservedEntries {
        ObservedEntries::default()
    }
    fn search_scope(&self) -> &ProjectSearchScope {
        &self.0
    }
}

fn empty_bound_rule() -> BoundRule {
    BoundRule {
        emit: BoundEmit {
            node: PlanNodeId::from(0_u32),
            subject: ColumnNumber::from(0_u32),
            key: Box::new([]),
        },
        cut: RuleCut::FileLocal,
        reads: RuleReads {
            filled: Box::new([]),
            declared: Box::new([]),
            tree: Box::new([]),
            hosted: Box::new([]),
        },
        crossings: Box::new([]),
    }
}

struct EmptyBind;
impl BindServicePort for EmptyBind {
    fn bind(&self, _: &Programs, request: BindRequest<'_>, _: &mut Dictionary) -> BoundPrograms {
        let entries = request
            .bindings
            .iter()
            .map(|worker| BindEntry {
                rule: worker.rule,
                binding: worker.binding,
                result: Ok(empty_bound_rule()),
            })
            .collect();
        BoundPrograms::from(BoundParts {
            plan: PreparedProgram::default(),
            nodes: StepNodes::from(BTreeMap::new()),
            inputs: Vec::new(),
            bindings: entries,
        })
    }
}

struct Reset;
impl<S> From<(&S, &mut ScreenScratch)> for Reset {
    fn from(_: (&S, &mut ScreenScratch)) -> Self {
        Self
    }
}
impl ScreenCleanupServicePort for Reset {
    fn clear_ephemeral_words(&mut self, _: TextCount) {}
    fn end_file_and_shrink(&mut self) {}
}
impl<'a, S, F> From<(&'a S, &'a F, &'a mut ScreenScratch)> for Bound<'a, S, &'a F> {
    fn from((screen, file, _): (&'a S, &'a F, &'a mut ScreenScratch)) -> Self {
        Self(screen, file)
    }
}
struct EmptyScreen;
impl Screen for EmptyScreen {
    type Recorder = Off;
    fn instruments(&self) -> &Off {
        &Off
    }
    type Preparation<'a, W>
        = Self
    where
        Self: 'a,
        W: SourceWordsServicePort + 'a;
    type Session<'a, F>
        = Bound<'a, Self, &'a F>
    where
        F: ScreenFileServicePort + 'a;
    type Cleanup<'a> = Reset;
}
impl<W> From<(&Self, &W)> for EmptyScreen {
    fn from(_: (&Self, &W)) -> Self {
        Self
    }
}
impl ScreenPreparationServicePort for EmptyScreen {
    fn prepare_screens(
        &self,
        _: &Programs,
        _: &ScreenRequirements,
        _: &BoundPrograms,
        _: &[RuleOrdinal],
        _: ScreenTarget<'_>,
        _: &mut Dictionary,
    ) -> Screens {
        Screens::empty()
    }
}
impl<F: ScreenFileServicePort> ScreenSessionServicePort for Bound<'_, EmptyScreen, &F> {
    fn contents(&mut self, _: &Screens, _: &[BindingNumber], _: &mut [Verdict]) {}
    fn checks(&mut self, _: &Screens, _: &[BindingNumber], _: &mut [Verdict]) {}
}

fn empty_group() -> PreparedGroup {
    PreparedGroup {
        bound: BoundPrograms::from(BoundParts {
            plan: PreparedProgram::default(),
            nodes: StepNodes::from(BTreeMap::new()),
            inputs: Vec::new(),
            bindings: Vec::new(),
        }),
        screens: Screens::empty(),
        dictionary: FrozenDictionary::default(),
        absent: AbsentWord::Missing,
        reserved_ids: Box::new([]),
        reserved: service_test::fake_store::table(Off).reserved_words(CellWord::from(0_u64)),
        kind_words: WordSlice::default(),
        fixed_field_words: WordSlice::default(),
        text_kinds: Box::new([]),
        walk: LanguageWalkSnapshot::default(),
        place_to_binding: FxHashMap::default(),
        refusals: FxHashMap::default(),
        cut_places: FxHashSet::default(),
        crossings: CrossingRegistry::default(),
        upfront_index: UpfrontRelationIndex::default(),
        release_schedule: ReleaseSchedule::default(),
        requirement_bindings: Count::from(0_usize),
        requirement_programs: Count::from(0_usize),
    }
}

fn binding_spec(load: usize, rule: u32, layout: BindingLayout) -> ScanBinding {
    ScanBinding {
        load: Count::from(load),
        rule: RuleOrdinal::from(rule),
        slice: BindingSlice::Ordinary,
        hosted: Box::new([]),
        layout,
        given: Box::new([]),
    }
}

fn make_group_with_reads(places: &[(BindingPlace, Option<Relation>)]) -> PreparedGroup {
    let mut place_to_binding = FxHashMap::default();
    let entries = places
        .iter()
        .enumerate()
        .map(|(idx, &(place, rel))| {
            let bnum = BindingNumber(Count::from(idx));
            let _old = place_to_binding.insert(place, bnum);
            let filled = rel.map_or_else(Vec::new, |relation| {
                vec![FilledRead {
                    relation,
                    demand: Demand::Exists,
                }]
            });
            BindEntry {
                rule: RuleOrdinal::from(u32::try_from(idx).unwrap_or(0_u32)),
                binding: bnum,
                result: Ok(BoundRule {
                    emit: BoundEmit {
                        node: PlanNodeId::from(0_u32),
                        subject: ColumnNumber::from(0_u32),
                        key: Box::new([]),
                    },
                    cut: RuleCut::FileLocal,
                    reads: RuleReads {
                        filled: filled.into_boxed_slice(),
                        declared: Box::new([]),
                        tree: Box::new([]),
                        hosted: Box::new([]),
                    },
                    crossings: Box::new([]),
                }),
            }
        })
        .collect();
    PreparedGroup {
        bound: BoundParts {
            plan: PreparedProgram::default(),
            nodes: StepNodes::from(BTreeMap::new()),
            inputs: Vec::new(),
            bindings: entries,
        }
        .into(),
        screens: Screens::empty(),
        dictionary: FrozenDictionary::default(),
        absent: AbsentWord::Missing,
        reserved_ids: Box::new([]),
        reserved: service_test::fake_store::table(Off).reserved_words(CellWord::from(0_u64)),
        kind_words: WordSlice::default(),
        fixed_field_words: WordSlice::default(),
        text_kinds: Box::new([]),
        walk: LanguageWalkSnapshot::default(),
        place_to_binding,
        refusals: FxHashMap::default(),
        cut_places: FxHashSet::default(),
        crossings: CrossingRegistry::default(),
        upfront_index: UpfrontRelationIndex::default(),
        release_schedule: ReleaseSchedule::default(),
        requirement_bindings: Count::from(places.len()),
        requirement_programs: Count::from(0_usize),
    }
}

fn visit_policy() -> impl FileVisitServicePort<Store> {
    crate::file_visit::factory::new(
        FilePreparation {
            stores: Store::default(),
            bind: EmptyBind,
            prepare_screens: EmptyScreen,
        },
        service_test::fake_store::trees(Off).locate(),
        GroupPreparation {
            catalog: catalog_snapshot::factory::new(service_test::catalog(Off), Off),
            upfront: upfront_fill::factory::new(words(), Off),
            registrar: crossing_origins::factory::new(Off),
        },
        VocabularyResources {
            terms: service_test::catalog(Off).terms(),
            dictionaries: service_test::dictionaries(Off),
            table: service_test::fake_store::table(Off),
        },
        file_relations::factory::new(
            service_test::dictionaries(Off),
            service_test::fake_store::table(Off),
            Off,
        ),
        service_test::worker,
        Off,
    )
}

fn words() -> impl FileInputsServicePort + Clone + Send + Sync {
    file_inputs::factory::new(
        file_relations::factory::new(
            service_test::dictionaries(Off),
            service_test::fake_store::table(Off),
            Off,
        ),
        service_test::fake_store::trees(Off).lookup().clone(),
        crate::demand::factory::new(Off),
        Off,
    )
}

fn check<'a, 's, 'f, E, F>(
    service: &'a E,
    worker: &'a mut ScanScratch<
        's,
        Store,
        impl LocateServicePort,
        (),
        Off,
        impl RunServicePort<Store>,
    >,
    sink: &'a mut RecordingSink,
    projects: &'a [impl ProjectTablesServicePort<Off>],
    observe: &'a StubObserve,
    lent: LentFileLoan<'f, F>,
) -> impl EvaluationSessionServicePort<<Store as Tables>::Answers> + 'a
where
    's: 'a,
    'f: 'a,
    E: EvaluationServicePort<Store, Off>,
    F: FactSource + 'f,
{
    E::Session::from((service, worker, sink, projects, observe, lent))
}

fn translate_word(
    scratch: &mut ScanScratch<
        '_,
        TestStore,
        impl LocateServicePort,
        (),
        Off,
        impl RunServicePort<Store>,
    >,
    key: GroupKey,
    text: &[u8],
) -> (TextId, CellWord) {
    let dict_service = service_test::dictionaries(Off);
    let mut dict = dict_service.layer(&FrozenDictionary::default());
    let id = dict_service.intern(&mut dict, TextBytes::from(text));
    let wg = scratch
        .core
        .as_mut()
        .expect("core")
        .groups
        .get_mut(&key)
        .expect("group");
    let map = file_relations::factory::new(dict_service, service_test::fake_store::table(Off), Off)
        .snapshot(
            &mut wg.file_word_cache,
            &dict,
            &mut wg.dictionary,
            &wg.reserved,
        );
    (
        id,
        service_test::fake_store::table(Off)
            .run_word(&map, CellWord::from(u64::from(u32::from(id)))),
    )
}

type ManifestEvalSetup<'s, V> = (
    ScanScratch<
        's,
        Store,
        <V as FileVisitServicePort<Store>>::Locate,
        (),
        Off,
        <V as FileVisitServicePort<Store>>::Worker,
    >,
    GroupKey,
);

fn make_manifest_eval_scratch<'s, V>(
    visit: &'s V,
    shared: &'s SharedScan<'s, <TestStore as PackTablesServicePort>::Packed>,
    places: &'s [BindingPlace],
) -> ManifestEvalSetup<'s, V>
where
    V: FileVisitServicePort<Store>,
{
    let mut core =
        visit.open_core_with_hosts(shared, WorkerShare(Count::from(1_usize)), JobRules(places));
    open_lang(visit, &mut core, FileLanguage::Unclaimed);
    let key = GroupKey {
        load: Count::from(0_usize),
        language: FileLanguage::Unclaimed,
    };
    let open_counters = core.open_counters;
    (
        ScanScratch::from_parts(Some(core), open_counters, Vec::new(), Off),
        key,
    )
}

fn manifest_test_programs() -> Programs {
    let dict_service = service_test::dictionaries(Off);
    let mut dict = dict_service.layer(&FrozenDictionary::default());
    let absent = dict_service.reserve(&mut dict, TextBytes::from(&b""[..]));
    Programs::from(ProgramParts {
        symbols: dict_service.freeze(dict),
        absent,
        catalogs: Vec::new(),
        rules: Vec::new(),
    })
}

#[test]
fn evaluate_file_body_emits_manifest_and_resets_on_project_tables_error() {
    let programs = manifest_test_programs();
    let req = ScreenRequirements::for_programs(&programs);
    let loads = [ScanLoad {
        programs: &programs,
        requirements: &req,
    }];
    let bindings = [ScanBinding {
        load: Count::from(0_usize),
        rule: RuleOrdinal::from(0_u32),
        slice: BindingSlice::Ordinary,
        hosted: Box::new([]),
        layout: BindingLayout::Selected(Count::from(0_usize)),
        given: Box::new([]),
    }];
    let places = [BindingPlace(Count::from(0_usize))];
    let targets = [ScanTarget {
        language: FileLanguage::Unclaimed,
        bindings: &places,
    }];
    let paths = [SourcePath::from("project.manifest")];
    let hosts: [EmptyHost; 0] = [];
    let visit = visit_policy();
    let shared = service_test::prepare_visit(&visit, &hosts).share_with_hosts(ScanInputs {
        loads: &loads,
        bindings: &bindings,
        languages: &[],
        targets: &targets,
        paths: &paths,
    });
    let (mut scratch, key) = make_manifest_eval_scratch(&visit, &shared, &places);
    let observe = StubObserve(ProjectSearchScope::Undeclared);
    let root = RootPath::from("/repo".to_owned());
    let eval_svc = service_test::evaluation_with(EmptyScreen, Off);
    let empty_projects: [EmptyProject; 0] = [];
    let file = ScanFile {
        file: FileId::from(0_u32),
        path: paths[0],
        language: FileLanguage::Unclaimed,
        read: FileRead::Available {
            bytes: FileBytes::from(&b"k=v"[..]),
            executable: ExecutablePermission::NotExecutable,
        },
        rules: EnabledRules {
            selection: SelectionNumber::from(0_u32),
            rules: &[],
        },
        naming: LanguageNaming::Detected,
        project: ProjectNotes::Wanted {
            manifest: ManifestRole::Manifest,
        },
        executable: Ok(ExecutablePermission::NotExecutable),
        root: &root,
    };
    let (mut findings, mut sink) = (FileAnswers::default(), RecordingSink::default());
    check(
        &eval_svc,
        &mut scratch,
        &mut sink,
        &empty_projects,
        &observe,
        LentFileLoan::<'_, NoFactSource>::Absent,
    )
    .evaluate_file_body(&file, &FileDemand::default(), &mut findings)
    .status
    .expect("evaluate ok");
    assert_eq!(
        sink.manifests,
        [(file.file, ManifestText::from("k=v".to_owned()))]
    );
    assert_project_table_error_resets_word_state(
        &eval_svc,
        &mut scratch,
        &observe,
        key,
        &file,
        places[0],
        &mut findings,
    );
}

fn assert_project_table_error_resets_word_state<Eval>(
    eval_svc: &Eval,
    scratch: &mut ScanScratch<
        '_,
        Store,
        impl LocateServicePort,
        (),
        Off,
        impl RunServicePort<Store>,
    >,
    observe: &StubObserve,
    key: GroupKey,
    file: &ScanFile<'_>,
    binding: BindingPlace,
    findings: &mut FileAnswers<<TestStore as Tables>::Answers>,
) where
    Eval: EvaluationServicePort<Store, Off>,
{
    let (id_file1, stale_word) = translate_word(scratch, key, b"stale_from_file1");
    let fail_projects = [EmptyProject { fail: true }];
    let enabled = [EnabledRule {
        binding,
        syntax: SyntaxGate::AnySyntax,
        rows: RowKeeping::OnePerKey,
        request: RequestPlace::from(0_u32),
    }];
    let err_file = ScanFile {
        file: file.file,
        path: file.path,
        language: file.language,
        read: file.read,
        rules: EnabledRules {
            selection: file.rules.selection,
            rules: &enabled,
        },
        naming: file.naming,
        project: ProjectNotes::Unwanted,
        executable: file.executable,
        root: file.root,
    };
    let mut noop_sink = RecordingSink::default();
    let err_res = check(
        eval_svc,
        scratch,
        &mut noop_sink,
        &fail_projects,
        observe,
        LentFileLoan::<'_, NoFactSource>::Absent,
    )
    .evaluate_file_body(&err_file, &FileDemand::default(), findings);
    assert!(matches!(err_res.status, Err(ScanError::ProjectTables(_))));

    let (id_file2, fresh_word) = translate_word(scratch, key, b"fresh_in_file2");
    assert_eq!(id_file1, id_file2);
    let wg = scratch
        .core
        .as_mut()
        .expect("core")
        .groups
        .get(&key)
        .expect("group");
    let fresh_id = TextId::from(u32::try_from(u64::from(fresh_word)).expect("u32 id"));
    assert_eq!(
        service_test::dictionaries(Off).text(&wg.dictionary, fresh_id),
        TextBytes::from(&b"fresh_in_file2"[..]),
    );
    assert_eq!(
        service_test::dictionaries(Off)
            .find(&wg.dictionary, TextBytes::from(&b"stale_from_file1"[..])),
        TextLookup::Missing,
    );
    assert_eq!(fresh_word, stale_word);
}

struct StubCarryDispatch<O, E> {
    origins: O,
    eval: E,
    groups: [GroupKey; 2],
    shape: Shape,
}

struct StubCarryTurn<'a, 'data, 'state, 'scan, O, E, Exec: RunServicePort<TestStore>> {
    dispatch: &'a StubCarryDispatch<O, E>,
    loop_ctx: &'a RuleLoopContext<'data, TestStore>,
    state: &'a mut RuleDispatchState<'state, 'scan, TestStore, Exec>,
}

impl<
    O: CrossingOriginsServicePort + Send + Sync,
    E: RuleEvalServicePort<TestStore, Off> + Send + Sync,
> RuleDispatchServicePort<TestStore> for StubCarryDispatch<O, E>
{
    type Kit = Off;
    type Eval = E;
    type Origins = O;
    fn eval(&self) -> &E {
        &self.eval
    }
    fn origins(&self) -> &O {
        &self.origins
    }
    type Turn<'a, 'data, 'f, 'state, 'scan, F, Loc, Exec>
        = StubCarryTurn<'a, 'data, 'state, 'scan, O, E, Exec>
    where
        Self: 'a,
        'data: 'a,
        'state: 'a,
        'scan: 'state,
        'f: 'a,
        TestStore: 'data + 'scan,
        F: FactAccess + 'f,
        Loc: FnMut(ByteSpan, FileBytes<'_>) -> AnswerPlace + 'a,
        Exec: RunServicePort<TestStore> + 'state;
}

impl<'a, 'data, 'f, 'state, 'scan, O, E, F, Loc, Exec>
    From<(
        &'a StubCarryDispatch<O, E>,
        &'a RuleLoopContext<'data, TestStore>,
        &'a mut LentFileLoan<'f, F>,
        &'a mut RuleDispatchState<'state, 'scan, TestStore, Exec>,
        &'a mut Loc,
    )> for StubCarryTurn<'a, 'data, 'state, 'scan, O, E, Exec>
where
    F: FactAccess,
    Exec: RunServicePort<TestStore>,
{
    fn from(
        (dispatch, loop_ctx, _lent, state, _locate): (
            &'a StubCarryDispatch<O, E>,
            &'a RuleLoopContext<'data, TestStore>,
            &'a mut LentFileLoan<'f, F>,
            &'a mut RuleDispatchState<'state, 'scan, TestStore, Exec>,
            &'a mut Loc,
        ),
    ) -> Self {
        Self {
            dispatch,
            loop_ctx,
            state,
        }
    }
}

impl<O: CrossingOriginsServicePort, E, Exec: RunServicePort<TestStore>> RuleTurnServicePort
    for StubCarryTurn<'_, '_, '_, '_, O, E, Exec>
{
    fn evaluate_enabled_rule(self, rule_idx: Count, enabled: &EnabledRule) {
        let ordinal = usize::from(rule_idx);
        if ordinal < 2_usize {
            let key = self.dispatch.groups[ordinal];
            let wg = self.state.groups.get_mut(&key).expect("group");
            let prep = wg.buffers.writes().prepare(&self.dispatch.shape);
            let mut w = wg.buffers.writes().write(&prep, RowCount::from(1_usize));
            w.row(&[CellWord::from(1_u64)]);
            let input = self.dispatch.origins.stage_entry(
                self.state.group_batches.entry(key).or_default(),
                StageCarry {
                    output: CrossingLookup::Unregistered,
                    restriction: CarryRestriction::Restricted,
                    table: w.finish(),
                    row_count: RowCount::from(1_usize),
                    retained: &[ColumnNumber::from(0_u32)],
                    ownership: CarryTableOwnership::Borrowed,
                },
                self.state.next_block,
            );
            self.state.queued_frontiers.push(QueuedFrontier {
                binding: enabled.binding,
                request: enabled.request,
                group: FrontierScope::Group(key),
                kind: QueuedFrontierKind::Rows {
                    inputs: vec![input],
                    partial: Vec::new(),
                },
            });
            self.state.findings.rules.push(RuleOutcome {
                binding: enabled.binding,
                answer: RuleAnswer::Empty {
                    partial: Vec::new(),
                },
            });
        } else {
            assert_eq!(self.loop_ctx.file.language, FileLanguage::Unclaimed);
            self.state.queued_frontiers.push(QueuedFrontier {
                binding: enabled.binding,
                request: enabled.request,
                group: FrontierScope::Unscoped,
                kind: QueuedFrontierKind::SyntaxRejected,
            });
            self.state.findings.rules.push(RuleOutcome {
                binding: enabled.binding,
                answer: RuleAnswer::SyntaxRejected,
            });
        }
    }
}

fn carry_failure_evaluation_svc(
    groups: [GroupKey; 2],
    shape: Shape,
) -> impl EvaluationServicePort<Store, Off> {
    super::factory::new(
        screening_pass::factory::new(
            EmptyScreen,
            service_test::symbols(Off),
            word_projection::factory::new(service_test::dictionaries(Off), Off),
            upfront_fill::factory::new(words(), Off),
            Off,
        ),
        StubCarryDispatch {
            origins: crossing_origins::factory::new(Off),
            eval: rule_eval::factory::new(
                crate::answers::factory::new(Off),
                crate::completeness::factory::new(Off),
                service_test::graph::operators(Off),
                words(),
                Off,
            ),
            groups,
            shape,
        },
        upfront_fill::factory::new(words(), Off),
        Off,
    )
}

#[test]
fn carry_failure_is_isolated_across_groups_via_evaluate_file_body() {
    let places = [0_usize, 1, 2].map(|i| BindingPlace(Count::from(i)));
    let bindings = [
        binding_spec(0, 0, BindingLayout::NoneNeeded),
        binding_spec(1, 0, BindingLayout::NoneNeeded),
        binding_spec(0, 1, BindingLayout::NoneNeeded),
    ];
    let (key0, key1) = (
        GroupKey {
            load: Count::from(0_usize),
            language: FileLanguage::Unclaimed,
        },
        GroupKey {
            load: Count::from(1_usize),
            language: FileLanguage::Unclaimed,
        },
    );
    let shared = SharedScan {
        frozen: FrozenScan {
            bindings: &bindings,
            vocabularies: Box::new([]),
            paths: &[],
            catalog: catalog_snapshot::service_test::snapshot(),
            groups: crate::file_visit::types::PreparedGroups(BTreeMap::from([
                (key0, empty_group()),
                (key1, empty_group()),
            ])),
            target_languages: FxHashSet::default(),
            cut_bindings: FxHashSet::default(),
            open_counters: OpenCounters::default(),
        },
        host_tables: SharedHostTables::default(),
    };
    let visit = visit_policy();
    let mut core = visit.open_core_with_hosts(
        &shared,
        WorkerShare(Count::from(1_usize)),
        JobRules(&places),
    );
    open_lang(&visit, &mut core, FileLanguage::Unclaimed);
    let open_counters = core.open_counters;
    let mut scratch = ScanScratch::from_parts(Some(core), open_counters, Vec::new(), Off);
    let observe = StubObserve(ProjectSearchScope::Undeclared);
    let root = RootPath::from("/repo".to_owned());
    let enabled = [0_u32, 1, 2].map(|i| EnabledRule {
        binding: places[usize::try_from(i).unwrap_or(0)],
        syntax: SyntaxGate::AnySyntax,
        rows: RowKeeping::OnePerKey,
        request: RequestPlace::from(i),
    });
    let file = make_two_load_file(
        SourcePath::from("a.src"),
        FileLanguage::Unclaimed,
        &enabled,
        &root,
    );
    let shape = Shape::from(vec![ShapeColumn {
        name: ColumnName::from("n".to_owned()),
        kind: CellKind::Number,
    }]);
    let eval_svc = carry_failure_evaluation_svc([key0, key1], shape);
    let mut sink = RecordingSink {
        carry_failure: Some(TableError::NoSuchColumn {
            name: ColumnName::from("missing".to_owned()),
            shape: Shape::from(Vec::new()),
        }),
        ..RecordingSink::default()
    };
    let (mut findings, empty_projects): (_, Vec<EmptyProject>) =
        (FileAnswers::default(), Vec::new());
    let res = check(
        &eval_svc,
        &mut scratch,
        &mut sink,
        &empty_projects,
        &observe,
        LentFileLoan::<'_, NoFactSource>::Absent,
    )
    .evaluate_file_body(&file, &FileDemand::default(), &mut findings);
    res.status.expect("carry isolation completes");
    assert_eq!(sink.carry_calls, 2_usize);
    assert_eq!(
        sink.states,
        vec![
            (places[0], true, false),
            (places[1], false, false),
            (places[2], false, true)
        ]
    );
}

#[test]
fn project_tables_are_keyed_per_group_and_propagate_errors() {
    let places = [0_usize, 1, 2].map(|i| BindingPlace(Count::from(i)));
    let bindings = [
        binding_spec(0, 0, BindingLayout::Selected(Count::from(0_usize))),
        binding_spec(1, 0, BindingLayout::Selected(Count::from(0_usize))),
        binding_spec(0, 1, BindingLayout::NoneNeeded),
    ];
    let (key0, key1) = (
        GroupKey {
            load: Count::from(0_usize),
            language: FileLanguage::Unclaimed,
        },
        GroupKey {
            load: Count::from(1_usize),
            language: FileLanguage::Unclaimed,
        },
    );
    let groups = BTreeMap::from([(key0, empty_group()), (key1, empty_group())]);
    let frozen = FrozenScan {
        bindings: &bindings,
        vocabularies: Box::new([]),
        paths: &[],
        catalog: catalog_snapshot::service_test::snapshot(),
        groups: crate::file_visit::types::PreparedGroups(groups),
        target_languages: FxHashSet::default(),
        cut_bindings: FxHashSet::default(),
        open_counters: OpenCounters::default(),
    };
    let shared = SharedScan {
        frozen,
        host_tables: SharedHostTables::default(),
    };
    let visit = visit_policy();
    let mut core = visit.open_core_with_hosts(
        &shared,
        WorkerShare(Count::from(1_usize)),
        JobRules(&places),
    );
    open_lang(&visit, &mut core, FileLanguage::Unclaimed);
    let open_counters = core.open_counters;
    let mut scratch = ScanScratch::from_parts(Some(core), open_counters, Vec::new(), Off);
    let observe = StubObserve(ProjectSearchScope::Undeclared);
    let root = RootPath::from("/repo".to_owned());
    let enabled = [0_u32, 1, 2].map(|i| EnabledRule {
        binding: places[usize::try_from(i).unwrap_or(0)],
        syntax: SyntaxGate::AnySyntax,
        rows: RowKeeping::OnePerKey,
        request: RequestPlace::from(i),
    });
    let file = make_two_load_file(
        SourcePath::from("a.src"),
        FileLanguage::Unclaimed,
        &enabled,
        &root,
    );
    let eval_svc = service_test::evaluation_with(EmptyScreen, Off);
    let ok_projects = [CountingProject {
        calls: AtomicUsize::new(0_usize),
        malformed: false,
    }];
    let mut sink = RecordingSink::default();
    let mut findings = FileAnswers::default();
    let ok_res = check(
        &eval_svc,
        &mut scratch,
        &mut sink,
        &ok_projects,
        &observe,
        LentFileLoan::<'_, NoFactSource>::Absent,
    )
    .evaluate_file_body(&file, &FileDemand::default(), &mut findings);
    ok_res.status.expect("populate ok");
    assert_eq!(ok_projects[0].calls.load(Ordering::Relaxed), 2_usize);
    assert_eq!(ok_res.counters.visit_projects, Count::from(2_usize));

    let bad_projects = [CountingProject {
        calls: AtomicUsize::new(0_usize),
        malformed: true,
    }];
    let err_res = check(
        &eval_svc,
        &mut scratch,
        &mut sink,
        &bad_projects,
        &observe,
        LentFileLoan::<'_, NoFactSource>::Absent,
    )
    .evaluate_file_body(&file, &FileDemand::default(), &mut findings);
    assert!(matches!(
        err_res.status,
        Err(ScanError::ProjectTables(FileRefusal::Fill { .. }))
    ));
}

#[test]
fn scoped_lazy_fill_failure_preserves_unrelated_syntax_rejected_and_certified_rules() {
    let rel = service_test::catalog(Off).all()[0];
    let places = [0_usize, 1, 2].map(|i| BindingPlace(Count::from(i)));
    let bindings = [
        binding_spec(0, 0, BindingLayout::NoneNeeded),
        binding_spec(1, 0, BindingLayout::NoneNeeded),
        binding_spec(0, 1, BindingLayout::NoneNeeded),
    ];
    let (key0, key1) = (
        GroupKey {
            load: Count::from(0_usize),
            language: FileLanguage::Unclaimed,
        },
        GroupKey {
            load: Count::from(1_usize),
            language: FileLanguage::Unclaimed,
        },
    );
    let groups = BTreeMap::from([
        (
            key0,
            make_group_with_reads(&[(places[0], Some(rel)), (places[2], None)]),
        ),
        (key1, make_group_with_reads(&[(places[1], Some(rel))])),
    ]);
    let frozen = FrozenScan {
        bindings: &bindings,
        vocabularies: Box::new([]),
        paths: &[],
        catalog: catalog_snapshot::service_test::snapshot(),
        groups: crate::file_visit::types::PreparedGroups(groups),
        target_languages: FxHashSet::default(),
        cut_bindings: FxHashSet::default(),
        open_counters: OpenCounters::default(),
    };
    let mk_rule = |binding| EnabledRule {
        binding,
        syntax: SyntaxGate::AnySyntax,
        rows: RowKeeping::OnePerKey,
        request: RequestPlace::from(0_u32),
    };
    let scoped = [
        mk_rule(places[0]),
        mk_rule(places[0]),
        mk_rule(places[0]),
        mk_rule(places[2]),
        mk_rule(places[1]),
    ];
    let mut findings = FileAnswers::<<TestStore as Tables>::Answers> {
        rules: [places[0], places[0], places[0], places[2], places[1]]
            .into_iter()
            .enumerate()
            .map(|(i, binding)| RuleOutcome {
                binding,
                answer: if i == 1 {
                    RuleAnswer::SyntaxRejected
                } else {
                    RuleAnswer::Empty {
                        partial: Vec::new(),
                    }
                },
            })
            .collect(),
    };
    let failed = FxHashMap::from_iter([(key0, vec![rel])]);
    let certified = FxHashSet::from_iter([Count::from(2_usize)]);
    service::apply_scoped_lazy_failures_for_test(
        &failed,
        FileLanguage::Unclaimed,
        &scoped,
        &certified,
        &frozen,
        &mut findings,
        Count::from(0_usize),
    );
    assert!(matches!(
        findings.rules[0].answer,
        RuleAnswer::Refused(FileRefusal::IncompleteFill)
    ));
    assert!(matches!(
        findings.rules[1].answer,
        RuleAnswer::SyntaxRejected
    ));
    assert!(
        findings.rules[2..]
            .iter()
            .all(|outcome| matches!(outcome.answer, RuleAnswer::Empty { .. }))
    );
}

struct CountingFacts<D> {
    dictionaries: D,
    fill_calls: usize,
    named_calls: usize,
}

impl<D: InternServicePort<Instruments = Off>> FactSource for CountingFacts<D> {
    fn completeness(&self) -> FileCompleteness {
        FileCompleteness {
            syntax: SyntaxCompleteness::Complete,
            lexical: SyntaxCompleteness::Complete,
        }
    }

    type Fill<'a, W>
        = Output<'a, Self, &'a mut W>
    where
        Self: 'a,
        W: TableFill + 'a;
    type Named<'a, 'b, W>
        = Output<'a, Self, &'a mut [&'b mut W]>
    where
        Self: 'a,
        'b: 'a,
        W: TableFill + 'b;
    fn fills_are_complete(&self) -> FillCompleteness {
        FillCompleteness::Incomplete
    }

    fn notes(&mut self, _tree: &FileColumns, _bytes: ByteSlice<'_>, _out: &mut Bytes) {}

    fn render(
        &mut self,
        _request: RenderRequest<'_>,
        _words: &mut Dictionary,
    ) -> Result<RenderOutcome, WalkError> {
        Ok(RenderOutcome::NotApplicable)
    }
}

fn assert_both_groups_have_shared_function_row(
    scratch: &mut ScanScratch<
        '_,
        TestStore,
        impl LocateServicePort,
        (),
        Off,
        impl RunServicePort<Store>,
    >,
    catalog: &CatalogSnapshot,
    keys: [GroupKey; 2],
) {
    let fn_ord = CatalogView::from((catalog, Relation::Function)).number;

    if let Some(core_ref) = scratch.core.as_mut() {
        for key in keys {
            let group = core_ref.groups.get(&key).expect("group present");
            let slot = group
                .fact_cache
                .slots
                .get(usize::from(fn_ord))
                .and_then(OnceCell::get)
                .expect("Function slot populated");
            let RelationSlot::Table(tbl) = slot else {
                panic!("expected Table slot for {key:?}");
            };
            let reader = core_ref.reader_store.read(tbl);
            assert_eq!(reader.rows(), RowCount::from(1_usize));
            let sym_raw = u32::try_from(u64::from(
                reader.cell(RowNumber::from(0_u32), ColumnNumber::from(1_u32)),
            ))
            .unwrap_or(u32::MAX);
            assert_eq!(
                <&[u8]>::from(
                    service_test::dictionaries(Off).text(&group.dictionary, TextId::from(sym_raw))
                ),
                b"fn_shared"
            );
        }
    }
}

fn build_single_root_tree() -> impl TreeReadServicePort {
    let mut tree = TreesServicePort::empty(&service_test::fake_store::trees(Off));
    let sink = tree.writer(Count::from(2_usize));
    sink.enter_node(0_u16.into(), 0_u16.into(), Offset::from(0_u32));
    sink.leave_node(Offset::from(4_u32));
    let _done = sink.finished();
    tree
}

static TWO_LOAD_NAMED_COLS: [FileColumn; 1] = [FileColumn {
    name: NameRef::literal("val"),
    kind: CellKind::Symbol,
}];
static TWO_LOAD_NAMED_SCHEMA: FileRelation = FileRelation {
    name: NameRef::literal("custom.shared"),
    columns: &TWO_LOAD_NAMED_COLS,
};

fn open_lang<'s, V>(
    visit: &'s V,
    core: &mut ScanScratchCore<'s, TestStore, V::Locate, V::Worker>,
    language: FileLanguage,
) where
    V: FileVisitServicePort<Store>,
{
    V::LanguageOpener::from((visit, core)).ensure_language_groups_opened(language);
}

fn open_two_load_scratch<'s, 'p>(
    visit: &'s impl FileVisitServicePort<
        TestStore,
        Locate = impl LocateServicePort,
        Worker = impl RunServicePort<Store>,
    >,
    shared: &'s SharedScan<'p, <TestStore as PackTablesServicePort>::Packed>,
    places: &'s [BindingPlace],
    language: FileLanguage,
) -> ScanScratch<'s, TestStore, impl LocateServicePort, (), Off, impl RunServicePort<Store>>
where
    'p: 's,
{
    let mut core =
        visit.open_core_with_hosts(shared, WorkerShare(Count::from(1_usize)), JobRules(places));
    open_lang(visit, &mut core, language);
    let open_counters = core.open_counters;
    ScanScratch::from_parts(Some(core), open_counters, Vec::new(), Off)
}

fn make_two_load_file<'f>(
    path: SourcePath<'f>,
    lang: FileLanguage,
    enabled: &'f [EnabledRule],
    root: &'f RootPath,
) -> ScanFile<'f> {
    ScanFile {
        file: FileId::from(0_u32),
        path,
        language: lang,
        read: FileRead::Available {
            bytes: FileBytes::from(&b"demo"[..]),
            executable: ExecutablePermission::NotExecutable,
        },
        rules: EnabledRules {
            selection: SelectionNumber::from(0_u32),
            rules: enabled,
        },
        naming: LanguageNaming::Detected,
        project: ProjectNotes::Unwanted,
        executable: Ok(ExecutablePermission::NotExecutable),
        root,
    }
}

fn make_two_load_frozen<'p>(
    lang: FileLanguage,
    places: &[BindingPlace; 2],
    bindings: &'p [ScanBinding],
    paths: &'p [SourcePath<'p>],
) -> (
    SharedScan<'p, <TestStore as PackTablesServicePort>::Packed>,
    [GroupKey; 2],
) {
    let keys = [
        GroupKey {
            load: Count::from(0_usize),
            language: lang,
        },
        GroupKey {
            load: Count::from(1_usize),
            language: lang,
        },
    ];
    let groups = BTreeMap::from([
        (
            keys[0],
            make_group_with_reads(&[(places[0], Some(Relation::Function))]),
        ),
        (
            keys[1],
            make_group_with_reads(&[(places[1], Some(Relation::Function))]),
        ),
    ]);
    let frozen = FrozenScan {
        bindings,
        vocabularies: Box::new([]),
        paths,
        catalog: catalog_snapshot::service_test::snapshot(),
        groups: crate::file_visit::types::PreparedGroups(groups),
        target_languages: FxHashSet::default(),
        cut_bindings: FxHashSet::default(),
        open_counters: OpenCounters::default(),
    };
    (
        SharedScan {
            frozen,
            host_tables: SharedHostTables::default(),
        },
        keys,
    )
}

struct ChecksReadingFunctionScreen;
impl Screen for ChecksReadingFunctionScreen {
    type Recorder = Off;
    fn instruments(&self) -> &Off {
        &Off
    }
    type Preparation<'a, W>
        = Self
    where
        Self: 'a,
        W: SourceWordsServicePort + 'a;
    type Session<'a, F>
        = Bound<'a, Self, &'a F>
    where
        F: ScreenFileServicePort + 'a;
    type Cleanup<'a> = Reset;
}
impl<W> From<(&Self, &W)> for ChecksReadingFunctionScreen {
    fn from(_: (&Self, &W)) -> Self {
        Self
    }
}
impl ScreenPreparationServicePort for ChecksReadingFunctionScreen {
    fn prepare_screens(
        &self,
        _: &Programs,
        _: &ScreenRequirements,
        _: &BoundPrograms,
        _: &[RuleOrdinal],
        _: ScreenTarget<'_>,
        _: &mut Dictionary,
    ) -> Screens {
        Screens::empty()
    }
}
impl<F: ScreenFileServicePort> ScreenSessionServicePort
    for Bound<'_, ChecksReadingFunctionScreen, &F>
{
    fn contents(&mut self, _: &Screens, _: &[BindingNumber], _: &mut [Verdict]) {}
    fn checks(&mut self, _: &Screens, _: &[BindingNumber], _: &mut [Verdict]) {
        let _rows = self.1.facts(Relation::Function);
    }
}

fn two_load_enabled(places: [BindingPlace; 2]) -> [EnabledRule; 2] {
    [
        EnabledRule {
            binding: places[0],
            syntax: SyntaxGate::AnySyntax,
            rows: RowKeeping::EveryRow,
            request: RequestPlace::from(0_u32),
        },
        EnabledRule {
            binding: places[1],
            syntax: SyntaxGate::AnySyntax,
            rows: RowKeeping::EveryRow,
            request: RequestPlace::from(1_u32),
        },
    ]
}

fn checks_screening_pass() -> impl ScreeningPassServicePort<Off> {
    screening_pass::factory::new(
        ChecksReadingFunctionScreen,
        service_test::symbols(Off),
        word_projection::factory::new(service_test::dictionaries(Off), Off),
        upfront_fill::factory::new(words(), Off),
        Off,
    )
}

fn screen_with_pass<P, F>(
    pass: &P,
    file: &ScanFile<'_>,
    lend: FileLend<'_, '_, F>,
    projects: &[EmptyProject],
    scratch: &mut ScanScratch<
        '_,
        Store,
        impl LocateServicePort,
        (),
        Off,
        impl RunServicePort<Store>,
    >,
) -> ScreenedFile
where
    P: ScreeningPassServicePort<Off>,
    F: FactSource,
{
    P::File::from((pass, file, projects, lend, scratch)).pass()
}

#[test]
fn two_loads_on_one_language_fill_each_catalog_and_named_relation_only_once() {
    let lang = FileLanguage::Claimed(LanguageNumber::from(0_u32));
    let places = [
        BindingPlace(Count::from(0_usize)),
        BindingPlace(Count::from(1_usize)),
    ];
    let bindings = [0_usize, 1].map(|load| binding_spec(load, 0, BindingLayout::NoneNeeded));
    let paths = [SourcePath::from("src/shared.ext")];
    let (shared, keys) = make_two_load_frozen(lang, &places, &bindings, &paths);
    let visit = visit_policy();
    let mut scratch = open_two_load_scratch(&visit, &shared, &places, lang);
    let tree = build_single_root_tree();
    let mut facts = CountingFacts {
        dictionaries: service_test::dictionaries(Off),
        fill_calls: 0_usize,
        named_calls: 0_usize,
    };
    let (mut fact_words, mut named_words) = (
        service_test::dictionaries(Off).layer(&FrozenDictionary::default()),
        service_test::dictionaries(Off).layer(&FrozenDictionary::default()),
    );
    let (notes, fields, mut symbols) =
        (Bytes::default(), FieldNames(Vec::new()), Symbols::default());
    let lent = LentFile {
        tree: tree.as_ref(),
        words: &[],
        fact_words: &mut fact_words,
        named_words: &mut named_words,
        fields: &fields,
        completeness: FileCompleteness {
            syntax: SyntaxCompleteness::Complete,
            lexical: SyntaxCompleteness::Complete,
        },
        notes: &notes,
        facts: &mut facts,
        symbols: &mut symbols,
    };
    let (observe, root) = (
        StubObserve(ProjectSearchScope::Undeclared),
        RootPath::from("/repo".to_owned()),
    );
    let empty_projects: [EmptyProject; 0] = [];
    let enabled = two_load_enabled(places);
    let file = make_two_load_file(paths[0], lang, &enabled, &root);
    let demand = FileDemand {
        named: vec![&TWO_LOAD_NAMED_SCHEMA],
        ..FileDemand::default()
    };
    let pass = checks_screening_pass();
    let file_lend = FileLend::Lent(LentWalk {
        tree: lent.tree,
        words: lent.words,
        fact_words: lent.fact_words,
        named_words: lent.named_words,
        fields: lent.fields,
        completeness: lent.completeness,
        notes: lent.notes,
        facts: lent.facts,
        symbols: lent.symbols,
    });
    let screened = screen_with_pass(&pass, &file, file_lend, &empty_projects, &mut scratch);
    assert_eq!(screened.as_ref().len(), 2_usize);
    assert_eq!(lent.facts.fill_calls, 1_usize);
    assert_both_groups_have_shared_function_row(&mut scratch, &shared.frozen.catalog, keys);

    let eval_svc = service_test::evaluation_with(EmptyScreen, Off);
    let (mut findings, mut sink) = (FileAnswers::default(), RecordingSink::default());
    let file_named = make_two_load_file(paths[0], lang, &[], &root);
    check(
        &eval_svc,
        &mut scratch,
        &mut sink,
        &empty_projects,
        &observe,
        LentFileLoan::Lent(lent),
    )
    .evaluate_file_body(&file_named, &demand, &mut findings)
    .status
    .expect("evaluate_file_body succeeds");
    assert_eq!(facts.fill_calls, 1_usize);
    assert_eq!(facts.named_calls, 1_usize);
}

#[test]
fn absent_named_relation_materializes_empty_table_without_language_lend() {
    let lang = FileLanguage::Claimed(LanguageNumber::from(0_u32));
    let places = [
        BindingPlace(Count::from(0_usize)),
        BindingPlace(Count::from(1_usize)),
    ];
    let bindings = [0_usize, 1].map(|load| binding_spec(load, 0, BindingLayout::NoneNeeded));
    let paths = [SourcePath::from("src/other.rs")];
    let (shared, _keys) = make_two_load_frozen(lang, &places, &bindings, &paths);
    let visit = visit_policy();
    let mut scratch = open_two_load_scratch(&visit, &shared, &places, lang);
    let (observe, root) = (
        StubObserve(ProjectSearchScope::Undeclared),
        RootPath::from("/repo".to_owned()),
    );
    let empty_projects: [EmptyProject; 0] = [];
    let demand = FileDemand {
        absent_named: vec![&TWO_LOAD_NAMED_SCHEMA],
        ..FileDemand::default()
    };
    let eval_svc = service_test::evaluation_with(EmptyScreen, Off);
    let (mut findings, mut sink) = (FileAnswers::default(), RecordingSink::default());
    let file_absent = make_two_load_file(paths[0], lang, &[], &root);
    check(
        &eval_svc,
        &mut scratch,
        &mut sink,
        &empty_projects,
        &observe,
        LentFileLoan::<'_, NoFactSource>::Absent,
    )
    .evaluate_file_body(&file_absent, &demand, &mut findings)
    .status
    .expect("absent_named must materialize empty tables cleanly without language lend");
}

struct Output<'a, F, W>(&'a mut F, W);
impl<'a, F, W> From<(&'a mut F, W)> for Output<'a, F, W> {
    fn from((state, writer): (&'a mut F, W)) -> Self {
        Self(state, writer)
    }
}
impl<D: InternServicePort, W: TableFill> CatalogFillServicePort
    for Output<'_, CountingFacts<D>, &mut W>
{
    fn fill(self, relation: Relation, _: &Demand, words: &mut Dictionary) -> FactAnswer {
        let out = self.1;
        self.0.fill_calls += 1_usize;
        if relation == Relation::Function {
            let sym = self
                .0
                .dictionaries
                .intern(words, TextBytes::from(&b"fn_shared"[..]));
            let mut c0 = out.take();
            c0.push(CellWord::from(0_u64));
            out.column(c0);
            let mut c1 = out.take();
            c1.push(CellWord::from(u64::from(u32::from(sym))));
            out.column(c1);
            let mut c2 = out.take();
            c2.push(CellWord::from(0_u64));
            out.column(c2);
            let mut c3 = out.take();
            c3.push(CellWord::from(0_u64));
            out.column(c3);
        }
        FactAnswer::Answered(FillExtent::Whole)
    }
}
impl<D: InternServicePort, W: TableFill> NamedFillServicePort
    for Output<'_, CountingFacts<D>, &mut [&mut W]>
{
    fn named(
        self,
        request: NamedRequest<'_, '_>,
    ) -> ryo_language::connection::concepts::facts::types::NamedFillOutcomes {
        let out = self.1;
        self.0.named_calls += 1_usize;
        let sym = self
            .0
            .dictionaries
            .intern(request.words, TextBytes::from(&b"named_shared"[..]));
        for sink in out {
            let mut c0 = sink.take();
            c0.push(CellWord::from(u64::from(u32::from(sym))));
            sink.column(c0);
        }
        ryo_language::connection::concepts::facts::types::NamedFillOutcomes(vec![
            Ok(
                FileRows::Complete
            );
            request
                .relations
                .len()
        ])
    }
}

#[test]
fn evaluation_instruments_accessor_records_configured_spans() {
    let recorder = Recorder::default();
    let inputs_svc = file_inputs::factory::new(
        file_relations::factory::new(
            service_test::dictionaries(Off),
            service_test::fake_store::table(Off),
            Off,
        ),
        service_test::trees(Off).lookup().clone(),
        crate::demand::factory::new(Off),
        recorder.clone(),
    );
    let upfront = upfront_fill::factory::new(inputs_svc.clone(), recorder.clone());
    let pass = screening_pass::factory::new(
        EmptyScreen,
        service_test::symbols(Off),
        word_projection::factory::new(service_test::dictionaries(Off), Off),
        upfront.clone(),
        recorder.clone(),
    );
    let eval_nodes = rule_eval::factory::new(
        crate::answers::factory::new(Off),
        crate::completeness::factory::new(Off),
        service_test::graph::operators(Off),
        inputs_svc,
        Off,
    );
    let dispatch = crate::scan::concepts::rule_dispatch::factory::new(
        eval_nodes,
        crate::scan::concepts::outcomes::factory::new(Off),
        crossing_origins::factory::new(Off),
        Off,
    );
    let eval_svc = super::factory::new::<Store, _>(pass, dispatch, upfront, recorder.clone());
    let point = instrumentation::point_literal(b"evaluation.instruments_test");
    let token = eval_svc.instruments().enter(point);
    eval_svc.instruments().leave(token, &[]);
    let snap = recorder.snapshot().expect("recorder snapshot succeeds");
    let recorded_calls = snap
        .threads
        .values()
        .next()
        .and_then(|thread| thread.points.get("evaluation.instruments_test"))
        .map_or(0, |stats| stats.calls);
    assert_eq!(
        recorded_calls, 1,
        "EvaluationServicePort::instruments must record spans on the configured recorder"
    );
}
