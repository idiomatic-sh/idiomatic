//! Unit tests for `EvaluationService`, `flush_carried_frontiers`, `populate_project_layouts`,
//! and `apply_scoped_lazy_failures`.

use super::service::{
    EvaluationService, apply_scoped_lazy_failures, flush_carried_frontiers,
    populate_project_layouts,
};
use crate::scan::concepts::answers::types::{AbsentWord, RowKeeping};
use crate::scan::concepts::crossing_origins::interface::ProjectTables;
use crate::scan::concepts::crossing_origins::types::{
    CarriedBlock, CarriedInput, FileTablesRequest, ProjectFileRead, WitnessAvailability,
};
use crate::scan::concepts::crossing_origins::types::{
    CarryBatch, CarryRestriction, CrossingRegistry,
};
use crate::scan::concepts::fact_access::types::NoFactSource;
use crate::scan::concepts::file_inputs::types::WordSlice;
use crate::scan::concepts::file_relations::interface::HostTables;
use crate::scan::concepts::file_relations::types::{CatalogSnapshot, LanguageWalkSnapshot};
use crate::scan::concepts::file_visit::service::FileVisitService;
use crate::scan::concepts::file_visit::types::{
    FileDemand, FrozenScan, GroupKey, PreparedGroup, ScanScratch,
};
use crate::scan::concepts::outcomes::types::{
    BindingPlace, FileAnswers, OpenCounters, RuleAnswer, RuleOutcome,
};
use crate::scan::concepts::rule_dispatch::types::{
    GroupLayoutKey, QueuedFrontier, QueuedFrontierKind,
};
use crate::scan::concepts::rule_eval::service::RuleEvalService;
use crate::scan::concepts::screening_pass::service::{ScreeningPassEnv, ScreeningPassService};
use crate::scan::errors::{FileRefusal, ProjectRefusal, ScanError};
use crate::scan::service_test::RecordingSink;
use crate::scan::service_test::fake_store::Store;
use crate::scan::types::{
    BindingLayout, EnabledRule, EnabledRules, ExecutablePermission, FileBytes, FileLanguage,
    FileRead, JobRules, ManifestRole, ProjectNotes, RequestPlace, ScanBinding, ScanFile,
    ScanInputs, ScanLoad, ScanTarget, SelectionNumber, SyntaxGate,
};
use crate::screen::interface::{ScreenFile, ScreenServicePort as Screen};
use crate::screen::types::{ScreenRequirements, ScreenScratch, ScreenTarget, Screens, Verdict};
use instrumentation::Off;
use rustc_hash::{FxHashMap, FxHashSet};
use ryo_language::{
    Bytes, FilePath, FileProject, LanguageNaming, NoteRequest, ObservedEntries, ObservedEntryState,
    ProjectSearchScope, RootPath, SourcePath, SymbolTableService,
};
use ryo_operators::prefix::interface::PrefixServicePort;
use ryo_operators::worker::interface::WorkerServicePort as _;
use ryo_operators::worker_write::interface::WorkerWriteServicePort as _;
use ryo_operators::{
    FileBuffers, HostedNumber, OperatorFault, PlanInputs, PlanNodeId, PreparedProgram, Resources,
    RuleOrdinal, Run,
};
use ryo_plan::{
    lower::types::{BindingNumber, BindingSlice},
    partition::types::RuleCut,
};
use ryo_programs::{
    BindEntry, BindRequest, BoundEmit, BoundPrograms, BoundRule, FilledRead, Programs, RuleReads,
    bind::interface::BindServicePort,
};
use ryo_relations::{
    CatalogService, TermsService, catalog::interface::Catalog as _, catalog::types::Relation,
    cells::types::FileId,
};
use ryo_symbols::intern::interface::InternServicePort as _;
use ryo_symbols::intern::types::Dictionary;
use ryo_symbols::lookup::interface::LookupServicePort as _;
use ryo_symbols::lookup::types::FrozenDictionary;
use ryo_symbols::lookup::types::TextBytes;
use ryo_table::table::interface::TableServicePort as _;
use ryo_table::{
    table::{
        errors::TableError,
        schema::{ColumnNumber, Shape},
        types::{CellKind, CellWord, ColumnName, Count, RowCount, ShapeColumn},
    },
    table_fill::interface::TableFillServicePort as TableFill,
    table_write::interface::TableWriteServicePort as _,
    tables::types::WorkerShare,
};
use ryo_tree::tree_read::interface::TreeReadServicePort as _;
use ryo_tree::trees::interface::TreesServicePort as _;
use std::collections::BTreeMap;
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};

type TestStore = Store;

struct EmptyHost;
impl HostTables for EmptyHost {
    fn shapes(&self) -> &[Shape] {
        &[]
    }
    fn columns(
        &self,
        _: HostedNumber,
    ) -> Result<
        impl Iterator<Item = impl ExactSizeIterator<Item = crate::HostValue<'_>>>,
        FileRefusal,
    > {
        Ok(std::iter::empty::<std::iter::Empty<crate::HostValue<'_>>>())
    }
}

struct EmptyProject {
    fail: bool,
}
impl<K: instrumentation::Instruments> ProjectTables<K> for EmptyProject {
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
    fn file_tables<O, W>(
        &self,
        _request: FileTablesRequest<'_, O, W>,
    ) -> Result<ProjectFileRead, FileRefusal>
    where
        O: FileProject,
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

impl<K: instrumentation::Instruments> ProjectTables<K> for CountingProject {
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
    fn file_tables<O, W>(
        &self,
        request: FileTablesRequest<'_, O, W>,
    ) -> Result<ProjectFileRead, FileRefusal>
    where
        O: FileProject,
        W: TableFill,
    {
        let _prev = self.calls.fetch_add(1_usize, Ordering::Relaxed);
        for (&rel, filler) in request.wanted.iter().zip(request.fills.iter_mut()) {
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
        ryo_programs::bound_programs(
            PreparedProgram::default(),
            ryo_plan::lower::types::StepNodes::from(BTreeMap::new()),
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
        _: &mut Dictionary,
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

struct PassEnv<D, A, T>(std::marker::PhantomData<(D, A, T)>);
impl<
    D: ryo_symbols::intern::interface::InternServicePort<Instruments = Off>,
    A: ryo_table::table::interface::TableServicePort,
    T: ryo_tree::trees::interface::TreesServicePort,
> ScreeningPassEnv for PassEnv<D, A, T>
{
    type Table = A;
    type Trees = T;
    type Dictionaries = D;
    type Screen = EmptyScreen;
    type Symbols = SymbolTableService;
    type Instruments = Off;
}

struct EmptyRunner<Prefix>(Prefix);
impl<Prefix: PrefixServicePort> Run<TestStore> for EmptyRunner<Prefix> {
    type Prefix = Prefix;
    fn prefix(&self) -> &Self::Prefix {
        &self.0
    }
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
            ryo_plan::lower::types::StepNodes::from(BTreeMap::new()),
            Vec::new(),
            Vec::new(),
        ),
        screens: Screens::empty(),
        dictionary: FrozenDictionary::default(),
        absent: AbsentWord::Missing,
        reserved_ids: Box::new([]),
        reserved: crate::scan::service_test::fake_store::table(Off)
            .reserved_words(CellWord::from(0_u64)),
        kind_words: WordSlice::default(),
        fixed_field_words: WordSlice::default(),
        text_kinds: Box::new([]),
        walk: LanguageWalkSnapshot::default(),
        place_to_binding: FxHashMap::default(),
        refusals: FxHashMap::default(),
        cut_places: FxHashSet::default(),
        crossings: CrossingRegistry::default(),
        upfront_index: crate::scan::concepts::file_visit::types::UpfrontRelationIndex::default(),
        release_schedule: crate::scan::concepts::file_visit::types::ReleaseSchedule::default(),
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
            ryo_plan::lower::types::StepNodes::from(BTreeMap::new()),
            Vec::new(),
            entries,
        ),
        screens: Screens::empty(),
        dictionary: FrozenDictionary::default(),
        absent: AbsentWord::Missing,
        reserved_ids: Box::new([]),
        reserved: crate::scan::service_test::fake_store::table(Off)
            .reserved_words(CellWord::from(0_u64)),
        kind_words: WordSlice::default(),
        fixed_field_words: WordSlice::default(),
        text_kinds: Box::new([]),
        walk: LanguageWalkSnapshot::default(),
        place_to_binding,
        refusals: FxHashMap::default(),
        cut_places: FxHashSet::default(),
        crossings: CrossingRegistry::default(),
        upfront_index: crate::scan::concepts::file_visit::types::UpfrontRelationIndex::default(),
        release_schedule: crate::scan::concepts::file_visit::types::ReleaseSchedule::default(),
        requirement_bindings: Count::from(places.len()),
        requirement_programs: Count::from(0_usize),
    }
}

fn translate_word(
    scratch: &mut ScanScratch<
        '_,
        TestStore,
        impl ryo_tree::locate::interface::LocateServicePort,
        EmptyHost,
        (),
        Off,
    >,
    key: GroupKey,
    text: &[u8],
) -> (ryo_symbols::lookup::types::TextId, CellWord) {
    let dict_service = ryo_symbols::factory::new(Off);
    let mut dict = dict_service.layer(&FrozenDictionary::default());
    let id = dict_service.intern(&mut dict, TextBytes::from(text));
    let wg = scratch
        .core_mut()
        .expect("core")
        .groups
        .get_mut(&key)
        .expect("group");
    let map = crate::scan::concepts::file_relations::service::RelationWords::new(
        dict_service,
        crate::scan::service_test::fake_store::table(Off),
    )
    .snapshot(
        &mut wg.file_word_cache,
        &dict,
        &mut wg.dictionary,
        &wg.reserved,
    );
    (
        id,
        crate::scan::service_test::fake_store::table(Off)
            .run_word(&map, CellWord::from(u64::from(u32::from(id)))),
    )
}

#[expect(
    clippy::too_many_lines,
    reason = "Regression test drives manifest emission and ProjectTables error cleanup across two file visits."
)]
#[test]
fn evaluate_file_body_emits_manifest_and_resets_on_project_tables_error() {
    let dict_service = ryo_symbols::factory::new(Off);
    let mut dict = dict_service.layer(&FrozenDictionary::default());
    let absent = dict_service.reserve(&mut dict, TextBytes::from(&b""[..]));
    let programs =
        ryo_programs::programs(dict_service.freeze(dict), absent, Vec::new(), Vec::new());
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
    let visit = FileVisitService::new(
        crate::scan::concepts::file_visit::types::FilePreparation {
            stores: Store::default(),
            bind: EmptyBind,
            prepare_screens: EmptyScreen,
        },
        crate::scan::service_test::fake_store::trees(Off).locate(),
        CatalogService,
        TermsService,
        ryo_symbols::factory::new(Off),
        crate::scan::service_test::fake_store::table(Off),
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
    let mut scratch = ScanScratch::from_parts(Some(core), open_counters, Vec::new(), Off);
    let observe = StubObserve(ProjectSearchScope::Undeclared);
    let root = RootPath::from("/repo".to_owned());
    let trees = crate::scan::service_test::fake_store::trees(Off);
    let pass = ScreeningPassService::<PassEnv<_, _, _>>::new(
        EmptyScreen,
        SymbolTableService,
        ryo_symbols::factory::new(Off),
        crate::scan::service_test::fake_store::table(Off),
        &trees,
        Off,
    );
    let eval_svc = EvaluationService::new(
        pass,
        RuleEvalService::new(
            EmptyRunner(ryo_operators::factory::new(Off, trees.lookup().clone()).prefix()),
            crate::scan::service_test::test_catalog(),
            ryo_symbols::factory::new(Off),
            crate::scan::service_test::fake_store::table(Off),
            trees.lookup().clone(),
            Off,
        ),
        ryo_symbols::factory::new(Off),
        crate::scan::service_test::fake_store::table(Off),
        trees.lookup().clone(),
        Off,
    );
    let mut file = ScanFile {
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
        observe: &observe,
        project_tables: &[],
        project: ProjectNotes::Wanted {
            manifest: ManifestRole::Manifest,
        },
        executable: Ok(ExecutablePermission::NotExecutable),
        root: &root,
    };
    let (mut findings, mut sink) = (FileAnswers::default(), RecordingSink::default());
    eval_svc
        .evaluate_file_body::<_, _, _, _, NoFactSource>(
            &file,
            &FileDemand::default(),
            None,
            &mut scratch,
            &mut findings,
            &mut sink,
        )
        .status
        .expect("evaluate ok");
    assert_eq!(
        sink.manifests,
        [(
            file.file,
            ryo_language::ManifestText::from("k=v".to_owned())
        )]
    );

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
    let mut noop_sink = RecordingSink::default();
    let err_res = eval_svc.evaluate_file_body::<_, _, _, _, NoFactSource>(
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
    let wg = scratch
        .core_mut()
        .expect("core")
        .groups
        .get(&key)
        .expect("group");
    let fresh_id = ryo_symbols::lookup::types::TextId::from(
        u32::try_from(u64::from(fresh_word)).expect("u32 id"),
    );
    assert_eq!(
        ryo_symbols::factory::new(Off).text(&wg.dictionary, fresh_id),
        TextBytes::from(&b"fresh_in_file2"[..]),
        "reset must flush file_word_cache so the same file-local TextId maps to the fresh word"
    );
    assert_eq!(
        ryo_symbols::factory::new(Off)
            .find(&wg.dictionary, TextBytes::from(&b"stale_from_file1"[..])),
        ryo_symbols::lookup::types::TextLookup::Missing,
        "reset must clear ephemeral dictionary entries back to base so dictionary memory stays bounded across files"
    );
    assert_eq!(
        fresh_word, stale_word,
        "ephemeral dictionary slot must be reclaimed after per-file reset"
    );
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
    let frozen = FrozenScan::<EmptyHost> {
        bindings: &bindings,
        languages: &[],
        paths: &[],
        hosted: &hosts,
        catalog: CatalogSnapshot::capture(&CatalogService),
        groups,
        target_languages: FxHashSet::default(),
        cut_bindings: FxHashSet::default(),
        open_counters: OpenCounters::default(),
    };
    let visit = FileVisitService::new(
        crate::scan::concepts::file_visit::types::FilePreparation {
            stores: Store::default(),
            bind: EmptyBind,
            prepare_screens: EmptyScreen,
        },
        crate::scan::service_test::fake_store::trees(Off).locate(),
        CatalogService,
        TermsService,
        ryo_symbols::factory::new(Off),
        crate::scan::service_test::fake_store::table(Off),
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
            let prep = wg.buffers.writes().prepare(&shape);
            let mut w =
                wg.buffers.writes().write(&prep, RowCount::from(1_usize));
            w.row(&[CellWord::from(1_u64)]);
            batches.entry(key).or_default().stage_entry(
                crate::scan::concepts::crossing_origins::types::StageCarry {
                    output: None,
                    restriction: CarryRestriction::Restricted,
                    table: w.finish(),
                    row_count: RowCount::from(1_usize),
                    retained: &[ColumnNumber::from(0_u32)],
                    ownership: crate::scan::concepts::crossing_origins::types::CarryTableOwnership::Borrowed,
                },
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
    let mut sink = RecordingSink {
        carry_failure: Some(TableError::NoSuchColumn {
            name: ColumnName::from("missing".to_owned()),
            shape: Shape::from(Vec::new()),
        }),
        ..RecordingSink::default()
    };
    flush_carried_frontiers::<_, _, _, Off>(
        FileId::from(0_u32),
        FileLanguage::Unclaimed,
        &batches,
        &queued,
        &mut core,
        &mut sink,
    );
    assert_eq!(sink.carry_calls, 2_usize);
    assert_eq!(
        sink.states,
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
            selection: SelectionNumber::from(0_u32),
            rules: &enabled,
        },
        naming: LanguageNaming::Detected,
        observe: &observe,
        project_tables: &ok_projects,
        project: ProjectNotes::Unwanted,
        executable: Ok(ExecutablePermission::NotExecutable),
        root: &root,
    };
    let populated = populate_project_layouts::<_, _, _, _, _, Off>(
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
        populate_project_layouts::<_, _, _, _, _, Off>(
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
    let frozen = FrozenScan::<()> {
        bindings: &bindings,
        languages: &[],
        paths: &[],
        hosted: &[],
        catalog: CatalogSnapshot::capture(&CatalogService),
        groups,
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

struct CountingFacts<D> {
    dictionaries: D,
    fill_calls: usize,
    named_calls: usize,
}

impl<D: ryo_symbols::intern::interface::InternServicePort<Instruments = Off>>
    ryo_language::FactSource for CountingFacts<D>
{
    fn completeness(&self) -> ryo_language::FileCompleteness {
        ryo_language::FileCompleteness {
            syntax: ryo_language::SyntaxCompleteness::Complete,
            lexical: ryo_language::SyntaxCompleteness::Complete,
        }
    }

    fn fill(
        &mut self,
        relation: Relation,
        _demand: &ryo_language::Demand,
        words: &mut Dictionary,
        out: &mut dyn TableFill,
    ) -> ryo_language::FactAnswer {
        self.fill_calls += 1_usize;
        if relation == Relation::Function {
            let sym = self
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
        ryo_language::FactAnswer::Answered(ryo_language::FillExtent::Whole)
    }

    fn fills_are_complete(&self) -> ryo_language::FillCompleteness {
        ryo_language::FillCompleteness::Incomplete
    }

    fn named(
        &mut self,
        request: ryo_language::NamedRequest<'_, '_>,
        out: &mut [&mut dyn TableFill],
    ) -> Vec<Result<ryo_language::FileRows, ryo_language::WalkError>> {
        self.named_calls += 1_usize;
        let sym = self
            .dictionaries
            .intern(request.words, TextBytes::from(&b"named_shared"[..]));
        for sink in out {
            let mut c0 = sink.take();
            c0.push(CellWord::from(u64::from(u32::from(sym))));
            sink.column(c0);
        }
        vec![Ok(ryo_language::FileRows::Complete); request.relations.len()]
    }

    fn notes(
        &mut self,
        _tree: &ryo_tree::tree_read::types::FileColumns,
        _bytes: ryo_language::ByteSlice<'_>,
        _out: &mut Bytes,
    ) {
    }

    fn render(
        &mut self,
        _request: ryo_language::RenderRequest<'_>,
        _words: &mut Dictionary,
    ) -> Result<ryo_language::RenderOutcome, ryo_language::WalkError> {
        Ok(ryo_language::RenderOutcome::NotApplicable)
    }
}

fn assert_both_groups_have_shared_function_row(
    scratch: &mut ScanScratch<
        '_,
        TestStore,
        impl ryo_tree::locate::interface::LocateServicePort,
        EmptyHost,
        (),
        Off,
    >,
    catalog: &CatalogSnapshot,
    keys: [GroupKey; 2],
) {
    use crate::scan::concepts::file_inputs::types::RelationSlot;
    use ryo_symbols::lookup::{interface::LookupServicePort as _, types::TextId};
    use ryo_table::{
        stored_read::interface::StoredReadServicePort as _,
        worker_tables::interface::WorkerTablesServicePort as _,
    };

    let fn_ord = catalog.number_of(Relation::Function);

    if let Some(core_ref) = scratch.core_mut() {
        for key in keys {
            let group = core_ref.groups.get(&key).expect("group present");
            let slot = group
                .fact_cache
                .slot(fn_ord)
                .and_then(std::cell::OnceCell::get)
                .expect("Function slot populated");
            let RelationSlot::Table(tbl) = slot else {
                panic!("expected Table slot for {key:?}");
            };
            let reader = core_ref.reader_store.read(tbl);
            assert_eq!(reader.rows(), RowCount::from(1_usize));
            let sym_raw = u32::try_from(u64::from(reader.cell(
                ryo_table::table::types::RowNumber::from(0_u32),
                ColumnNumber::from(1_u32),
            )))
            .unwrap_or(u32::MAX);
            assert_eq!(
                <&[u8]>::from(
                    ryo_symbols::factory::new(Off).text(&group.dictionary, TextId::from(sym_raw))
                ),
                b"fn_shared"
            );
        }
    }
}

fn build_single_root_tree() -> impl ryo_tree::tree_read::interface::TreeReadServicePort {
    use ryo_table::table::types::Offset;
    use ryo_tree::tree_events::interface::TreeEventsServicePort as _;

    let mut tree = ryo_tree::trees::interface::TreesServicePort::empty(
        &crate::scan::service_test::fake_store::trees(Off),
    );
    let sink = tree.writer(Count::from(2_usize));
    sink.enter_node(0_u16.into(), 0_u16.into(), Offset::from(0_u32));
    sink.leave_node(Offset::from(4_u32));
    let _done = sink.finished();
    tree
}

static TWO_LOAD_NAMED_COLS: [ryo_language::FileColumn; 1] = [ryo_language::FileColumn {
    name: ryo_relations::catalog::types::NameRef::literal("val"),
    kind: CellKind::Symbol,
}];
static TWO_LOAD_NAMED_SCHEMA: ryo_language::FileRelation = ryo_language::FileRelation {
    name: ryo_relations::catalog::types::NameRef::literal("custom.shared"),
    columns: &TWO_LOAD_NAMED_COLS,
};

fn open_two_load_scratch<'p>(
    frozen: &'p FrozenScan<'p, EmptyHost>,
    places: &'p [BindingPlace],
) -> ScanScratch<
    'p,
    TestStore,
    impl ryo_tree::locate::interface::LocateServicePort,
    EmptyHost,
    (),
    Off,
> {
    let visit = FileVisitService::new(
        crate::scan::concepts::file_visit::types::FilePreparation {
            stores: Store::default(),
            bind: EmptyBind,
            prepare_screens: EmptyScreen,
        },
        crate::scan::service_test::fake_store::trees(Off).locate(),
        CatalogService,
        TermsService,
        ryo_symbols::factory::new(Off),
        crate::scan::service_test::fake_store::table(Off),
        Off,
    );
    let core = visit.open_core(frozen, WorkerShare(Count::from(1_usize)), JobRules(places));
    let open_counters = core.open_counters;
    ScanScratch::from_parts(Some(core), open_counters, Vec::new(), Off)
}

fn make_two_load_file<'f>(
    path: SourcePath<'f>,
    lang: FileLanguage,
    enabled: &'f [EnabledRule],
    observe: &'f StubObserve,
    projects: &'f [EmptyProject],
    root: &'f RootPath,
) -> ScanFile<'f, EmptyProject, StubObserve> {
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
        observe,
        project_tables: projects,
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
    hosts: &'p [EmptyHost],
) -> (FrozenScan<'p, EmptyHost>, [GroupKey; 2]) {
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
    let frozen = FrozenScan::<EmptyHost> {
        bindings,
        languages: &[],
        paths,
        hosted: hosts,
        catalog: CatalogSnapshot::capture(&CatalogService),
        groups,
        target_languages: FxHashSet::default(),
        cut_bindings: FxHashSet::default(),
        open_counters: OpenCounters::default(),
    };
    (frozen, keys)
}

struct ChecksReadingFunctionScreen;
impl Screen for ChecksReadingFunctionScreen {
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
        file: &F,
        _: &mut ScreenScratch,
        _: &mut [Verdict],
    ) where
        F: ScreenFile,
    {
        let _rows = file.facts(Relation::Function);
    }
}

struct ChecksFunctionPassEnv<D, A, T>(std::marker::PhantomData<(D, A, T)>);
impl<
    D: ryo_symbols::intern::interface::InternServicePort<Instruments = Off>,
    A: ryo_table::table::interface::TableServicePort,
    T: ryo_tree::trees::interface::TreesServicePort,
> ScreeningPassEnv for ChecksFunctionPassEnv<D, A, T>
{
    type Table = A;
    type Trees = T;
    type Dictionaries = D;
    type Screen = ChecksReadingFunctionScreen;
    type Symbols = SymbolTableService;
    type Instruments = Off;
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

fn checks_screening_pass() -> ScreeningPassService<
    ChecksFunctionPassEnv<
        impl ryo_symbols::intern::interface::InternServicePort<Instruments = Off>,
        impl ryo_table::table::interface::TableServicePort,
        impl ryo_tree::trees::interface::TreesServicePort,
    >,
> {
    ScreeningPassService::<ChecksFunctionPassEnv<_, _, _>>::new(
        ChecksReadingFunctionScreen,
        SymbolTableService,
        ryo_symbols::factory::new(Off),
        crate::scan::service_test::fake_store::table(Off),
        &crate::scan::service_test::fake_store::trees(Off),
        Off,
    )
}

#[test]
fn two_loads_on_one_language_fill_each_catalog_and_named_relation_only_once() {
    use crate::scan::concepts::screening_pass::interface::ScreeningPass as _;
    use ryo_language::LanguageNumber;

    let lang = FileLanguage::Claimed(LanguageNumber::from(0_u32));
    let places = [
        BindingPlace(Count::from(0_usize)),
        BindingPlace(Count::from(1_usize)),
    ];
    let bindings = [0_usize, 1].map(|load| binding_spec(load, 0, BindingLayout::NoneNeeded));
    let (hosts, paths) = ([EmptyHost; 0], [SourcePath::from("src/shared.ext")]);
    let (frozen, keys) = make_two_load_frozen(lang, &places, &bindings, &paths, &hosts);
    let (mut scratch, tree) = (
        open_two_load_scratch(&frozen, &places),
        build_single_root_tree(),
    );
    let mut facts = CountingFacts {
        dictionaries: ryo_symbols::factory::new(Off),
        fill_calls: 0_usize,
        named_calls: 0_usize,
    };
    let (mut fact_words, mut named_words) = (
        ryo_symbols::factory::new(Off).layer(&FrozenDictionary::default()),
        ryo_symbols::factory::new(Off).layer(&FrozenDictionary::default()),
    );
    let (notes, fields, mut symbols) = (
        Bytes::default(),
        ryo_language::FieldNames(Vec::new()),
        ryo_language::Symbols::default(),
    );
    let mut lent_opt = Some(crate::scan::concepts::rule_eval::types::LentFile {
        tree: tree.as_ref(),
        words: &[],
        fact_words: &mut fact_words,
        named_words: &mut named_words,
        fields: &fields,
        completeness: ryo_language::FileCompleteness {
            syntax: ryo_language::SyntaxCompleteness::Complete,
            lexical: ryo_language::SyntaxCompleteness::Complete,
        },
        notes: &notes,
        facts: &mut facts,
        symbols: &mut symbols,
    });
    let (observe, root) = (
        StubObserve(ProjectSearchScope::Undeclared),
        RootPath::from("/repo".to_owned()),
    );
    let empty_projects: [EmptyProject; 0] = [];
    let enabled = two_load_enabled(places);
    let file = make_two_load_file(paths[0], lang, &enabled, &observe, &empty_projects, &root);
    let demand = FileDemand {
        named: vec![&TWO_LOAD_NAMED_SCHEMA],
        ..FileDemand::default()
    };
    let pass = checks_screening_pass();
    let file_lend = crate::scan::concepts::screening_pass::types::FileLend::Lent(
        lent_opt.as_mut().expect("lent").as_walk(),
    );
    let screened = pass.pass(&file, file_lend, &mut scratch);
    assert_eq!(screened.as_ref().len(), 2_usize);
    assert_eq!(lent_opt.as_ref().expect("lent").facts.fill_calls, 1_usize);
    assert_both_groups_have_shared_function_row(&mut scratch, &frozen.catalog, keys);

    let dictionaries = ryo_symbols::factory::new(Off);
    let table = crate::scan::service_test::fake_store::table(Off);
    let trees = crate::scan::service_test::fake_store::trees(Off);
    let reader = trees.lookup().clone();
    let evaluation_pass = ScreeningPassService::<PassEnv<_, _, _>>::new(
        EmptyScreen,
        SymbolTableService,
        dictionaries.clone(),
        table.clone(),
        &trees,
        Off,
    );
    let executor = RuleEvalService::new(
        EmptyRunner(ryo_operators::factory::new(Off, trees.lookup().clone()).prefix()),
        crate::scan::service_test::test_catalog(),
        dictionaries.clone(),
        table.clone(),
        reader.clone(),
        Off,
    );
    let eval_svc =
        EvaluationService::new(evaluation_pass, executor, dictionaries, table, reader, Off);
    let (mut findings, mut sink) = (FileAnswers::default(), RecordingSink::default());
    let file_named = make_two_load_file(paths[0], lang, &[], &observe, &empty_projects, &root);
    eval_svc
        .evaluate_file_body(
            &file_named,
            &demand,
            lent_opt,
            &mut scratch,
            &mut findings,
            &mut sink,
        )
        .status
        .expect("evaluate_file_body succeeds");
    assert_eq!(facts.fill_calls, 1_usize);
    assert_eq!(facts.named_calls, 1_usize);
}

#[test]
fn absent_named_relation_materializes_empty_table_without_language_lend() {
    use ryo_language::LanguageNumber;

    let lang = FileLanguage::Claimed(LanguageNumber::from(0_u32));
    let places = [
        BindingPlace(Count::from(0_usize)),
        BindingPlace(Count::from(1_usize)),
    ];
    let bindings = [0_usize, 1].map(|load| binding_spec(load, 0, BindingLayout::NoneNeeded));
    let (hosts, paths) = ([EmptyHost; 0], [SourcePath::from("src/other.rs")]);
    let (frozen, _keys) = make_two_load_frozen(lang, &places, &bindings, &paths, &hosts);
    let mut scratch = open_two_load_scratch(&frozen, &places);
    let (observe, root) = (
        StubObserve(ProjectSearchScope::Undeclared),
        RootPath::from("/repo".to_owned()),
    );
    let empty_projects: [EmptyProject; 0] = [];
    let demand = FileDemand {
        absent_named: vec![&TWO_LOAD_NAMED_SCHEMA],
        ..FileDemand::default()
    };
    let trees = crate::scan::service_test::fake_store::trees(Off);
    let pass = ScreeningPassService::<PassEnv<_, _, _>>::new(
        EmptyScreen,
        SymbolTableService,
        ryo_symbols::factory::new(Off),
        crate::scan::service_test::fake_store::table(Off),
        &trees,
        Off,
    );
    let eval_svc = EvaluationService::new(
        pass,
        RuleEvalService::new(
            EmptyRunner(ryo_operators::factory::new(Off, trees.lookup().clone()).prefix()),
            crate::scan::service_test::test_catalog(),
            ryo_symbols::factory::new(Off),
            crate::scan::service_test::fake_store::table(Off),
            trees.lookup().clone(),
            Off,
        ),
        ryo_symbols::factory::new(Off),
        crate::scan::service_test::fake_store::table(Off),
        trees.lookup().clone(),
        Off,
    );
    let (mut findings, mut sink) = (FileAnswers::default(), RecordingSink::default());
    let file_absent = make_two_load_file(paths[0], lang, &[], &observe, &empty_projects, &root);
    let lent_none: Option<crate::scan::concepts::rule_eval::types::LentFile<'_, NoFactSource>> =
        None;
    eval_svc
        .evaluate_file_body(
            &file_absent,
            &demand,
            lent_none,
            &mut scratch,
            &mut findings,
            &mut sink,
        )
        .status
        .expect("absent_named must materialize empty tables cleanly without language lend");
}
