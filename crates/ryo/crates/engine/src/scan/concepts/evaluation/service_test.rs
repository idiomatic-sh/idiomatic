//! Unit tests for `EvaluationService`, `flush_carried_frontiers`, `populate_project_layouts`,
//! and `apply_scoped_lazy_failures`.

use super::service::{
    EvaluationService, apply_scoped_lazy_failures, flush_carried_frontiers,
    populate_project_layouts,
};
use crate::scan::concepts::answers::types::{AbsentWord, RowKeeping};
use crate::scan::concepts::crossing_origins::interface::ProjectTables;
use crate::scan::concepts::crossing_origins::service::{
    CarryBatch, CarryRestriction, CrossingRegistry,
};
use crate::scan::concepts::crossing_origins::types::{
    CarriedBlock, CarriedInput, CutFrontier, ProjectFileRead, SinkEvent, WitnessAvailability,
};
use crate::scan::concepts::file_inputs::types::WordSlice;
use crate::scan::concepts::file_relations::interface::HostTables;
use crate::scan::concepts::file_relations::types::{CatalogSnapshot, LanguageWalkSnapshot};
use crate::scan::concepts::file_visit::service::FileVisitService;
use crate::scan::concepts::file_visit::types::{
    FileDemand, FrozenScan, FrozenScanState, GroupKey, PreparedGroup, ScanScratch,
};
use crate::scan::concepts::outcomes::types::{
    BindingPlace, FileAnswers, OpenCounters, RuleAnswer, RuleOutcome,
};
use crate::scan::concepts::rule_dispatch::types::{
    GroupLayoutKey, QueuedFrontier, QueuedFrontierKind,
};
use crate::scan::concepts::screening_pass::service::{ScreeningPassEnv, ScreeningPassService};
use crate::scan::errors::{FileRefusal, ProjectRefusal, ScanError};
use crate::scan::service_test::fake_store::{FakeStore, FakeStores};
use crate::scan::types::{
    BindingLayout, EnabledRule, EnabledRules, ExecutablePermission, FileBytes, FileLanguage,
    FileRead, JobRules, ManifestRole, ProjectNotes, RequestPlace, ScanBinding, ScanFile,
    ScanInputs, ScanLoad, ScanTarget, Selection, SyntaxGate,
};
use crate::screen::interface::{Screen, ScreenFile};
use crate::screen::types::{ScreenRequirements, ScreenScratch, ScreenTarget, Screens, Verdict};
use instrumentation::Off;
use rustc_hash::{FxHashMap, FxHashSet};
use ryo_language::{
    Bytes, FactSource, FilePath, FileProject, LanguageNaming, NoteRequest, ObservedEntries,
    ObservedEntryState, ProjectSearchScope, RootPath, SourcePath,
};
use ryo_operators::{
    FileBuffers, HostedNumber, OperatorFault, PlanInputs, PlanNodeId, PreparedProgram, Resources,
    RuleOrdinal, Run,
};
use ryo_plan::{BindingNumber, BindingSlice, RuleCut};
use ryo_programs::{
    Bind, BindEntry, BindRequest, BoundEmit, BoundPrograms, BoundRule, FilledRead, Programs,
    RuleReads,
};
use ryo_relations::{Catalog as _, CatalogService, FileId, Relation, TermsService};
use ryo_symbols::{Dictionary, FrozenDictionary, Intern, TextBytes};
use ryo_table::{
    CellKind, CellWord, ColumnName, ColumnNumber, Count, RowCount, Shape, ShapeColumn, TableError,
    TableFill, TableWrite as _, WorkerShare,
};
use ryo_tree::LocateService;
use std::collections::BTreeMap;
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};

type TestStore = FakeStore;

struct EmptyHost;
impl HostTables for EmptyHost {
    fn shapes(&self) -> &[Shape] {
        &[]
    }
    fn fill<W>(&self, _: HostedNumber, _: &mut Dictionary, _: &mut W) -> Result<(), FileRefusal>
    where
        W: TableFill,
    {
        Ok(())
    }
}

struct EmptyProject {
    fail: bool,
}
impl ProjectTables for EmptyProject {
    fn reads_in_visit(&self) -> NoteRequest {
        NoteRequest::Unwanted
    }
    fn witness<W>(
        &self,
        _: Relation,
        _: SourcePath<'_>,
        _: FileId,
        _: &mut Dictionary,
        _: &mut W,
    ) -> WitnessAvailability
    where
        W: TableFill,
    {
        WitnessAvailability::Unavailable
    }
    fn file_tables<W>(
        &self,
        _: FileId,
        _: SourcePath<'_>,
        _: &dyn FileProject,
        _: &Bytes,
        _: FileLanguage,
        _: &[Relation],
        _: &mut Dictionary,
        _: &mut [W],
    ) -> Result<ProjectFileRead, FileRefusal>
    where
        W: TableFill,
    {
        if self.fail {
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

impl ProjectTables for CountingProject {
    fn reads_in_visit(&self) -> NoteRequest {
        NoteRequest::Unwanted
    }
    fn witness<W>(
        &self,
        _: Relation,
        _: SourcePath<'_>,
        _: FileId,
        _: &mut Dictionary,
        _: &mut W,
    ) -> WitnessAvailability
    where
        W: TableFill,
    {
        WitnessAvailability::Unavailable
    }
    fn file_tables<W>(
        &self,
        _: FileId,
        _: SourcePath<'_>,
        _: &dyn FileProject,
        _: &Bytes,
        _: FileLanguage,
        wanted: &[Relation],
        _: &mut Dictionary,
        fills: &mut [W],
    ) -> Result<ProjectFileRead, FileRefusal>
    where
        W: TableFill,
    {
        let _prev = self.calls.fetch_add(1_usize, Ordering::Relaxed);
        for (&rel, filler) in wanted.iter().zip(fills.iter_mut()) {
            if self.malformed {
                let mut col = filler.take();
                col.push(CellWord::from(1_u64));
                filler.column(col);
                return Ok(ProjectFileRead {
                    partial: Vec::new(),
                    visit_projects: Count::from(1_usize),
                });
            }
            let col = filler.take();
            for _ in CatalogService.kinds(rel) {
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
impl Bind for EmptyBind {
    fn bind(&self, _: &Programs, request: BindRequest<'_>, _: &mut impl Intern) -> BoundPrograms {
        let entries = request
            .bindings
            .iter()
            .map(|worker| BindEntry {
                rule: worker.rule,
                binding: worker.binding,
                result: Ok(empty_bound_rule()),
            })
            .collect();
        ryo_programs::bound_programs(
            PreparedProgram::default(),
            ryo_plan::lower::service::step_nodes(BTreeMap::new()),
            Vec::new(),
            entries,
        )
    }
}

struct EmptyScreen;
impl Screen for EmptyScreen {
    fn prepare_screens(
        &self,
        _: &Programs,
        _: &ScreenRequirements,
        _: &BoundPrograms,
        _: &[RuleOrdinal],
        _: ScreenTarget<'_>,
        _: &mut impl Intern,
    ) -> Screens {
        Screens::empty()
    }
    fn contents<F>(
        &self,
        _: &Screens,
        _: &[BindingNumber],
        _: &F,
        _: &mut ScreenScratch,
        _: &mut [Verdict],
    ) where
        F: ScreenFile,
    {
    }
    fn checks<F>(
        &self,
        _: &Screens,
        _: &[BindingNumber],
        _: &F,
        _: &mut ScreenScratch,
        _: &mut [Verdict],
    ) where
        F: ScreenFile,
    {
    }
}

struct PassEnv;
impl ScreeningPassEnv for PassEnv {
    type Screen = EmptyScreen;
    type Instruments = Off;
}

struct EmptyRunner;
impl Run<TestStore> for EmptyRunner {
    fn run(
        &self,
        _: &PreparedProgram,
        _: PlanNodeId,
        _: &mut FileBuffers<TestStore>,
        _: &mut impl PlanInputs<TestStore>,
        _: &mut impl Resources,
    ) -> Result<(), OperatorFault> {
        Ok(())
    }
    fn as_of_excluding(
        &self,
        _: &PreparedProgram,
        _: PlanNodeId,
        _: &[CellWord],
        _: &mut FileBuffers<TestStore>,
        _: &mut impl PlanInputs<TestStore>,
        _: &mut impl Resources,
    ) -> Result<(), OperatorFault> {
        Ok(())
    }
}

fn empty_group() -> PreparedGroup {
    PreparedGroup {
        bound: ryo_programs::bound_programs(
            PreparedProgram::default(),
            ryo_plan::lower::service::step_nodes(BTreeMap::new()),
            Vec::new(),
            Vec::new(),
        ),
        screens: Screens::empty(),
        dictionary: FrozenDictionary::default(),
        absent: AbsentWord::Missing,
        reserved_ids: Box::new([]),
        kind_words: WordSlice::default(),
        fixed_field_words: WordSlice::default(),
        text_kinds: Box::new([]),
        walk: LanguageWalkSnapshot::default(),
        place_to_binding: FxHashMap::default(),
        refusals: FxHashMap::default(),
        cut_places: FxHashSet::default(),
        crossings: CrossingRegistry::default(),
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

fn rows_frontier(
    binding: BindingPlace,
    req: u32,
    group: GroupKey,
    input: CarriedInput,
) -> QueuedFrontier {
    QueuedFrontier {
        binding,
        request: RequestPlace::from(req),
        group: Some(group),
        kind: QueuedFrontierKind::Rows {
            inputs: vec![input],
            partial: Vec::new(),
        },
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
                    demand: ryo_operators::Demand::Exists,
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
        bound: ryo_programs::bound_programs(
            PreparedProgram::default(),
            ryo_plan::lower::service::step_nodes(BTreeMap::new()),
            Vec::new(),
            entries,
        ),
        screens: Screens::empty(),
        dictionary: FrozenDictionary::default(),
        absent: AbsentWord::Missing,
        reserved_ids: Box::new([]),
        kind_words: WordSlice::default(),
        fixed_field_words: WordSlice::default(),
        text_kinds: Box::new([]),
        walk: LanguageWalkSnapshot::default(),
        place_to_binding,
        refusals: FxHashMap::default(),
        cut_places: FxHashSet::default(),
        crossings: CrossingRegistry::default(),
        requirement_bindings: Count::from(places.len()),
        requirement_programs: Count::from(0_usize),
    }
}

fn translate_word(
    scratch: &mut ScanScratch<'_, TestStore, LocateService<Off>, EmptyHost>,
    key: GroupKey,
    text: &[u8],
) -> (ryo_symbols::TextId, CellWord) {
    let mut dict = ryo_symbols::intern::service::layer(&FrozenDictionary::default());
    let id = dict.intern(TextBytes::from(text));
    let wg = scratch
        .core_mut()
        .expect("core")
        .groups
        .get_mut(&key)
        .expect("group");
    let map = wg
        .file_word_cache
        .snapshot(&dict, &mut wg.dictionary, &wg.reserved);
    (
        id,
        ryo_table::table::service::run_word(&map, CellWord::from(u64::from(u32::from(id)))),
    )
}

#[expect(
    clippy::too_many_lines,
    reason = "Regression test drives manifest emission and ProjectTables error cleanup across two file visits."
)]
#[test]
fn evaluate_file_body_emits_manifest_and_resets_on_project_tables_error() {
    let mut dict = ryo_symbols::intern::service::layer(&FrozenDictionary::default());
    let absent = dict.reserve(TextBytes::from(&b""[..]));
    let programs = ryo_programs::programs(
        ryo_symbols::intern::service::freeze(dict),
        absent,
        Vec::new(),
        Vec::new(),
    );
    let req = ScreenRequirements::default();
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
    let visit = FileVisitService::new(
        FakeStores::default(),
        EmptyBind,
        EmptyScreen,
        LocateService::new(Off),
        CatalogService,
        TermsService,
        Off,
    );
    let shared = visit.share(ScanInputs {
        loads: &loads,
        bindings: &bindings,
        languages: &[],
        targets: &targets,
        paths: &paths,
        hosted: &hosts,
    });
    let core = visit.open_core(
        &shared,
        WorkerShare(Count::from(1_usize)),
        JobRules(&places),
    );
    let key = GroupKey {
        load: Count::from(0_usize),
        language: FileLanguage::Unclaimed,
    };
    let open_counters = core.open_counters;
    let mut scratch = ScanScratch::from_parts(Some(core), open_counters, Vec::new(), ());
    let observe = StubObserve(ProjectSearchScope::Undeclared);
    let root = RootPath::from("/repo".to_owned());
    let pass = ScreeningPassService::<PassEnv>::new(EmptyScreen, Off);
    let eval_svc = EvaluationService::new(pass, EmptyRunner, Off);
    let mut file = ScanFile {
        file: FileId::from(0_u32),
        path: paths[0],
        language: FileLanguage::Unclaimed,
        read: FileRead::Available {
            bytes: FileBytes::from(&b"k=v"[..]),
            executable: ExecutablePermission::NotExecutable,
        },
        rules: EnabledRules {
            selection: Selection::Individual,
            rules: &[],
        },
        naming: LanguageNaming::Detected,
        observe: &observe,
        project_tables: &[],
        project: ProjectNotes::Wanted {
            manifest: ManifestRole::Manifest,
        },
        executable: Ok(ExecutablePermission::NotExecutable),
        root: &root,
    };
    let (mut findings, mut manifests) = (FileAnswers::default(), Vec::new());
    {
        let mut sink = |event: SinkEvent<'_, '_, TestStore>| {
            if let SinkEvent::Manifest { file: fid, text } = event {
                manifests.push((fid, text));
            }
            Ok(())
        };
        eval_svc
            .evaluate_file_body::<dyn FactSource>(
                &file,
                &FileDemand::default(),
                None,
                &mut scratch,
                &mut findings,
                &mut sink,
            )
            .status
            .expect("evaluate ok");
    }
    assert_eq!(manifests.len(), 1_usize);

    let (id_file1, stale_word) = translate_word(&mut scratch, key, b"stale_from_file1");
    let fail_projects = [EmptyProject { fail: true }];
    let enabled = [EnabledRule {
        binding: places[0],
        syntax: SyntaxGate::AnySyntax,
        rows: RowKeeping::OnePerKey,
        request: RequestPlace::from(0_u32),
    }];
    file.rules.rules = &enabled;
    file.project_tables = &fail_projects;
    file.project = ProjectNotes::Unwanted;
    let mut noop_sink = |_: SinkEvent<'_, '_, TestStore>| Ok(());
    let err_res = eval_svc.evaluate_file_body::<dyn FactSource>(
        &file,
        &FileDemand::default(),
        None,
        &mut scratch,
        &mut findings,
        &mut noop_sink,
    );
    assert!(matches!(err_res.status, Err(ScanError::ProjectTables(_))));

    let (id_file2, fresh_word) = translate_word(&mut scratch, key, b"fresh_in_file2");
    assert_eq!(id_file1, id_file2);
    assert_ne!(fresh_word, stale_word);
}

#[expect(
    clippy::too_many_lines,
    reason = "Regression test exercises isolated carry failure, per-group project table keying, and TableError propagation on one two-group worker."
)]
#[test]
fn carry_failure_is_isolated_and_project_tables_are_keyed_per_group_and_propagate_errors() {
    let places = [0_usize, 1, 2].map(|i| BindingPlace(Count::from(i)));
    let bindings = [
        binding_spec(0, 0, BindingLayout::Selected(Count::from(0_usize))),
        binding_spec(1, 0, BindingLayout::Selected(Count::from(0_usize))),
        binding_spec(0, 1, BindingLayout::NoneNeeded),
    ];
    let key0 = GroupKey {
        load: Count::from(0_usize),
        language: FileLanguage::Unclaimed,
    };
    let key1 = GroupKey {
        load: Count::from(1_usize),
        language: FileLanguage::Unclaimed,
    };
    let groups = BTreeMap::from([(key0, empty_group()), (key1, empty_group())]);
    let hosts: [EmptyHost; 0] = [];
    let frozen = FrozenScan::<EmptyHost>::from_state(FrozenScanState {
        bindings: &bindings,
        languages: &[],
        paths: &[],
        hosted: &hosts,
        catalog: CatalogSnapshot::capture(&CatalogService),
        groups,
        cut_bindings: FxHashSet::default(),
        open_counters: OpenCounters::default(),
    });
    let visit = FileVisitService::new(
        FakeStores::default(),
        EmptyBind,
        EmptyScreen,
        LocateService::new(Off),
        CatalogService,
        TermsService,
        Off,
    );
    let mut core = visit.open_core(
        &frozen,
        WorkerShare(Count::from(1_usize)),
        JobRules(&places),
    );

    // 1) Non-colliding block numbers + isolated carry failure across groups.
    let shape = Shape::from(vec![ShapeColumn {
        name: ColumnName::from("n".to_owned()),
        kind: CellKind::Number,
    }]);
    let mut next_block = CarriedBlock::from(0_u32);
    let mut batches: BTreeMap<GroupKey, CarryBatch<TestStore>> = BTreeMap::new();
    let staged: Vec<CarriedInput> = [key0, key1]
        .into_iter()
        .map(|key| {
            let wg = core.groups.get_mut(&key).expect("group");
            let prep = ryo_operators::run::service::prepare(&mut wg.buffers, &shape);
            let mut w =
                ryo_operators::run::service::write(&mut wg.buffers, &prep, RowCount::from(1_usize));
            w.row(&[CellWord::from(1_u64)]);
            batches.entry(key).or_default().stage(
                None,
                CarryRestriction::Restricted,
                w.finish(),
                RowCount::from(1_usize),
                &[ColumnNumber::from(0_u32)],
                &mut next_block,
            )
        })
        .collect();
    assert_eq!(
        staged,
        vec![
            CarriedInput::Block(CarriedBlock::from(0_u32)),
            CarriedInput::Block(CarriedBlock::from(1_u32)),
        ]
    );
    let queued = vec![
        rows_frontier(places[0], 0, key0, staged[0]),
        rows_frontier(places[1], 1, key1, staged[1]),
        QueuedFrontier {
            binding: places[2],
            request: RequestPlace::from(2_u32),
            group: None,
            kind: QueuedFrontierKind::SyntaxRejected,
        },
    ];
    let (mut carry_calls, mut states) = (0_usize, Vec::new());
    let mut sink = |event: SinkEvent<'_, '_, TestStore>| match event {
        SinkEvent::Carry { .. } => {
            carry_calls += 1_usize;
            if carry_calls == 1_usize {
                Err(TableError::NoSuchColumn {
                    name: ColumnName::from("missing".to_owned()),
                    shape: Shape::from(Vec::new()),
                })
            } else {
                Ok(())
            }
        }
        SinkEvent::Frontier { binding, part, .. } => {
            states.push((
                binding,
                matches!(part, CutFrontier::Refused(_)),
                matches!(part, CutFrontier::SyntaxRejected),
            ));
            Ok(())
        }
        SinkEvent::Notes { .. } | SinkEvent::Manifest { .. } => Ok(()),
    };
    flush_carried_frontiers(
        FileId::from(0_u32),
        FileLanguage::Unclaimed,
        &batches,
        &queued,
        &mut core,
        &mut sink,
    );
    assert_eq!(carry_calls, 2_usize);
    assert_eq!(
        states,
        vec![
            (places[0], true, false),
            (places[1], false, false),
            (places[2], false, true),
        ]
    );

    // 2) Project tables keyed per (group, layout) and TableError propagated.
    let observe = StubObserve(ProjectSearchScope::Undeclared);
    let root = RootPath::from("/repo".to_owned());
    let enabled = [0_u32, 1, 2].map(|i| EnabledRule {
        binding: places[usize::try_from(i).unwrap_or(0)],
        syntax: SyntaxGate::AnySyntax,
        rows: RowKeeping::OnePerKey,
        request: RequestPlace::from(i),
    });
    let ok_projects = [CountingProject {
        calls: AtomicUsize::new(0_usize),
        malformed: false,
    }];
    let file = ScanFile {
        file: FileId::from(0_u32),
        path: SourcePath::from("a.src"),
        language: FileLanguage::Unclaimed,
        read: FileRead::Available {
            bytes: FileBytes::from(&b""[..]),
            executable: ExecutablePermission::NotExecutable,
        },
        rules: EnabledRules {
            selection: Selection::Individual,
            rules: &enabled,
        },
        naming: LanguageNaming::Detected,
        observe: &observe,
        project_tables: &ok_projects,
        project: ProjectNotes::Unwanted,
        executable: Ok(ExecutablePermission::NotExecutable),
        root: &root,
    };
    let populated = populate_project_layouts(
        &file,
        &[Verdict::Run; 3],
        &FxHashMap::default(),
        &Bytes::default(),
        &mut core,
    )
    .expect("populate ok");
    assert_eq!(ok_projects[0].calls.load(Ordering::Relaxed), 2_usize);
    assert!(populated.tables.contains_key(&GroupLayoutKey {
        group: key0,
        layout: Count::from(0_usize),
    }));
    assert!(populated.tables.contains_key(&GroupLayoutKey {
        group: key1,
        layout: Count::from(0_usize),
    }));

    let bad_projects = [CountingProject {
        calls: AtomicUsize::new(0_usize),
        malformed: true,
    }];
    assert!(matches!(
        populate_project_layouts(
            &ScanFile {
                project_tables: &bad_projects,
                ..file
            },
            &[Verdict::Run; 3],
            &FxHashMap::default(),
            &Bytes::default(),
            &mut core,
        ),
        Err(FileRefusal::Fill { .. })
    ));
}

#[test]
fn scoped_lazy_fill_failure_preserves_unrelated_syntax_rejected_and_certified_rules() {
    let rel = CatalogService.all()[0];
    let places = [0_usize, 1, 2].map(|i| BindingPlace(Count::from(i)));
    let bindings = [
        binding_spec(0, 0, BindingLayout::NoneNeeded),
        binding_spec(1, 0, BindingLayout::NoneNeeded),
        binding_spec(0, 1, BindingLayout::NoneNeeded),
    ];
    let key0 = GroupKey {
        load: Count::from(0_usize),
        language: FileLanguage::Unclaimed,
    };
    let key1 = GroupKey {
        load: Count::from(1_usize),
        language: FileLanguage::Unclaimed,
    };
    let groups = BTreeMap::from([
        (
            key0,
            make_group_with_reads(&[(places[0], Some(rel)), (places[2], None)]),
        ),
        (key1, make_group_with_reads(&[(places[1], Some(rel))])),
    ]);
    let frozen = FrozenScan::<()>::from_state(FrozenScanState {
        bindings: &bindings,
        languages: &[],
        paths: &[],
        hosted: &[],
        catalog: CatalogSnapshot::capture(&CatalogService),
        groups,
        cut_bindings: FxHashSet::default(),
        open_counters: OpenCounters::default(),
    });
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
    let mut findings = FileAnswers::<TestStore> {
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
    apply_scoped_lazy_failures(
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
