//! Unit tests for `RuleDispatchService` and `flush_buffer_counts`.

use super::interface::RuleDispatchServicePort as _;
use super::service::{RuleDispatchService, flush_buffer_counts};
use super::types::{PopulatedLayouts, QueuedFrontierKind, RuleDispatchState, RuleLoopContext};
use crate::scan::concepts::answers::types::RowKeeping;
use crate::scan::concepts::answers::types::{AbsentWord, AnswerPlace};
use crate::scan::concepts::crossing_origins::types::CarriedBlock;
use crate::scan::concepts::fact_access::interface::FactAccess;
use crate::scan::concepts::fact_access::types::NoFactSource;
use crate::scan::concepts::file_inputs::types::WordSlice;
use crate::scan::concepts::file_relations::interface::HostTables;
use crate::scan::concepts::file_relations::types::{CatalogSnapshot, LanguageWalkSnapshot};
use crate::scan::concepts::file_visit::service::FileVisitService;
use crate::scan::concepts::file_visit::types::FrozenScan;
use crate::scan::concepts::file_visit::types::{GroupKey, GroupWorkerState, PreparedGroup};
use crate::scan::concepts::file_visit::types::{
    ReleaseSchedule, ScanScratchCore, UpfrontRelationIndex,
};
use crate::scan::concepts::outcomes::types::PartialRead;
use crate::scan::concepts::outcomes::types::{
    BindingPlace, FileAnswers, OpenCounters, RuleAnswer, ScanCounters,
};
use crate::scan::concepts::rule_eval::interface::{
    NodeFactoryServicePort, NodeWorkerServicePort, RuleEvalServicePort,
};
use crate::scan::concepts::rule_eval::service::RuleEvalService;
use crate::scan::concepts::rule_eval::types::LentFile;
use crate::scan::concepts::rule_eval::types::{LocalEmitRequest, MaterializedCut, NodeEvalContext};
use crate::scan::errors::{BindingRefusal, FileRefusal};
use crate::scan::service_test::fake_store::Store;
use crate::scan::types::{BindingLayout, ScanBinding};
use crate::scan::types::{
    EnabledRule, EnabledRules, ExecutablePermission, FileBytes, FileLanguage, FileRead, JobRules,
    ProjectNotes, RequestPlace, ScanFile, ScanInputs, SelectionNumber, SyntaxGate,
};
use crate::screen::concepts::compile::types::{
    BindingWitnessPlan, DOMAIN_EMPTY, NEED_EMPTY, RootCertificate, RootIndex,
};
use crate::screen::concepts::exact::types::LocationColumn;
use crate::screen::concepts::witness_run::types::WitnessBitMask;
use crate::screen::interface::{ScreenFile, ScreenServicePort as Screen};
use crate::screen::types::{ScreenRequirements, ScreenScratch, ScreenTarget, Screens, Verdict};
use instrumentation::Off;
use rustc_hash::{FxHashMap, FxHashSet};
use ryo_language::{
    FilePath, FileProject, LanguageNaming, ObservedEntries, ObservedEntryState, ProjectSearchScope,
    RootPath, SourcePath,
};
use ryo_operators::prefix::interface::PrefixServicePort;
use ryo_operators::worker::interface::WorkerServicePort as _;
use ryo_operators::{
    ColumnSet, LogicalNode, OperatorCall, PlanInput, PlanInputList, Prepare as _, PrepareService,
    StepNumber, StepScope, SubjectScope,
};
use ryo_operators::{
    FileBuffers, HostedNumber, OperatorFault, PlanInputs, PlanNodeId, PreparedProgram, Resources,
    RuleOrdinal, Run, StepCount,
};
use ryo_plan::lower::types::BindingNumber;
use ryo_plan::{
    lower::types::BindingSlice,
    partition::types::{Crossing, CrossingBound, Cut, RuleCut},
};
use ryo_programs::{BindEntry, BoundCrossing, BoundEmit, BoundRule, RuleReads};
use ryo_programs::{BindRequest, BoundPrograms, Programs, bind::interface::BindServicePort};
use ryo_relations::{
    CatalogService, TermsService, cells::types::FileId, description::types::LanguageName,
};
use ryo_symbols::intern::interface::InternServicePort as _;
use ryo_table::table::interface::TableServicePort as _;
use ryo_tree::trees::interface::TreesServicePort as _;

use ryo_table::table::{
    schema::ColumnNumber,
    types::{ByteSpan, CellKind, CellWord, ColumnName, ShapeColumn},
};
use ryo_table::tables::interface::TablesServicePort as _;
use ryo_table::{
    table::{schema::Shape, types::Count},
    tables::types::WorkerShare,
};
use ryo_tree::tree_read::types::Presence;
use std::collections::BTreeMap;
use std::path::Path;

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

struct EmptyBind;
impl BindServicePort for EmptyBind {
    fn bind(
        &self,
        _programs: &Programs,
        _request: BindRequest<'_>,
        _words: &mut ryo_symbols::intern::types::Dictionary,
    ) -> BoundPrograms {
        ryo_programs::bound_programs(
            PreparedProgram::default(),
            ryo_plan::lower::types::StepNodes::from(BTreeMap::new()),
            Vec::new(),
            Vec::new(),
        )
    }
}

struct EmptyScreen;
impl Screen for EmptyScreen {
    fn prepare_screens(
        &self,
        _programs: &Programs,
        _requirements: &ScreenRequirements,
        _bound: &BoundPrograms,
        _admitted: &[RuleOrdinal],
        _target: ScreenTarget<'_>,
        _words: &mut ryo_symbols::intern::types::Dictionary,
    ) -> Screens {
        Screens::empty()
    }
    fn contents<F>(
        &self,
        _screens: &Screens,
        _bindings: &[BindingNumber],
        _file: &F,
        _scratch: &mut ScreenScratch,
        _verdicts: &mut [Verdict],
    ) where
        F: ScreenFile,
    {
    }
    fn checks<F>(
        &self,
        _screens: &Screens,
        _bindings: &[BindingNumber],
        _file: &F,
        _scratch: &mut ScreenScratch,
        _verdicts: &mut [Verdict],
    ) where
        F: ScreenFile,
    {
    }
}

struct InterruptRunner<'a, Prefix>(&'a std::sync::atomic::AtomicU32, Prefix);
impl<Prefix: PrefixServicePort> Run<TestStore> for InterruptRunner<'_, Prefix> {
    type Prefix = Prefix;
    fn prefix(&self) -> &Self::Prefix {
        &self.1
    }
    fn run(
        &self,
        _program: &PreparedProgram,
        _node: PlanNodeId,
        _buffers: &mut FileBuffers<TestStore>,
        _inputs: &mut impl PlanInputs<TestStore>,
        _resources: &mut impl Resources,
    ) -> Result<(), OperatorFault> {
        let _previous = self.0.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        Err(OperatorFault::Interrupted)
    }
    fn as_of_excluding(
        &self,
        _program: &PreparedProgram,
        _node: PlanNodeId,
        _excluded_files: &[CellWord],
        _buffers: &mut FileBuffers<TestStore>,
        _inputs: &mut impl PlanInputs<TestStore>,
        _resources: &mut impl Resources,
    ) -> Result<(), OperatorFault> {
        Ok(())
    }
}

struct DummyObserve(ProjectSearchScope);
impl FileProject for DummyObserve {
    fn entry(&self, _path: &Path) -> ObservedEntryState {
        ObservedEntryState::Unknown
    }
    fn entries(&self, _paths: &[FilePath]) -> ObservedEntries {
        ObservedEntries::default()
    }
    fn search_scope(&self) -> &ProjectSearchScope {
        &self.0
    }
}

fn make_empty_file<'a>(
    rules: &'a [EnabledRule],
    observe: &'a DummyObserve,
    projects: &'a [()],
    root: &'a RootPath,
) -> ScanFile<'a, (), DummyObserve> {
    ScanFile {
        file: FileId::from(0_u32),
        path: SourcePath::from("a.src"),
        language: FileLanguage::Unclaimed,
        read: FileRead::Available {
            bytes: FileBytes::from(&b""[..]),
            executable: ExecutablePermission::NotExecutable,
        },
        rules: EnabledRules {
            selection: SelectionNumber::from(0_u32),
            rules,
        },
        naming: LanguageNaming::Detected,
        observe,
        project_tables: projects,
        project: ProjectNotes::Unwanted,
        executable: Ok(ExecutablePermission::NotExecutable),
        root,
    }
}

#[test]
fn flush_buffer_counts_accumulates_without_overwriting_prior_totals() {
    let factory = Store::default();
    let buffers = FileBuffers::from(factory.worker(WorkerShare(Count::from(1_usize))));
    let mut counters = ScanCounters {
        step_runs: StepCount::from(5_u64),
        nodes_made: StepCount::from(3_u64),
        ..ScanCounters::default()
    };
    flush_buffer_counts(&buffers, &mut counters);
    assert_eq!(counters.step_runs, StepCount::from(5_u64));
    assert_eq!(counters.nodes_made, StepCount::from(3_u64));
}

type DispatchVisit<D, L, A> =
    FileVisitService<Store, EmptyBind, EmptyScreen, L, CatalogService, TermsService, D, A, Off>;
fn dispatch_visit() -> DispatchVisit<
    impl ryo_symbols::intern::interface::InternServicePort<Instruments = Off>,
    impl ryo_tree::locate::interface::LocateServicePort,
    impl ryo_table::table::interface::TableServicePort,
> {
    FileVisitService::new(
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
    )
}

#[test]
fn evaluate_enabled_rule_records_initial_refusal_and_never_drops_slots() {
    let hosts: [EmptyHost; 0] = [];
    let visit = dispatch_visit();
    let empty_prepared = visit.share(ScanInputs {
        loads: &[],
        bindings: &[],
        languages: &[],
        targets: &[],
        paths: &[],
        hosted: &hosts,
    });
    assert!(empty_prepared.state().groups.is_empty());
    let init_place = BindingPlace(Count::from(0_usize));
    let cut_place = BindingPlace(Count::from(7_usize));
    let non_cut_place = BindingPlace(Count::from(8_usize));
    let mut cut_bindings = FxHashSet::default();
    let _inserted = cut_bindings.insert(cut_place);
    let frozen = FrozenScan::<EmptyHost> {
        bindings: &[],
        languages: &[],
        paths: &[],
        hosted: &hosts,
        catalog: CatalogSnapshot::capture(&CatalogService),
        groups: BTreeMap::new(),
        target_languages: FxHashSet::default(),
        cut_bindings,
        open_counters: OpenCounters::default(),
    };
    let mut core = visit.open_core(&frozen, WorkerShare(Count::from(1_usize)), JobRules(&[]));
    let observe = DummyObserve(ProjectSearchScope::Undeclared);
    let root = RootPath::from("/repo".to_owned());
    let projects: [(); 0] = [];
    let enabled_rules =
        [(init_place, 0_u32), (cut_place, 3), (non_cut_place, 4)].map(|(binding, request)| {
            EnabledRule {
                binding,
                syntax: SyntaxGate::AnySyntax,
                rows: RowKeeping::OnePerKey,
                request: RequestPlace::from(request),
            }
        });
    let file = make_empty_file(&enabled_rules, &observe, &projects, &root);
    let mut initial_refusals = FxHashMap::default();
    let _old = initial_refusals.insert(
        Count::from(0_usize),
        FileRefusal::Unbound(BindingRefusal::from("missing".to_owned())),
    );
    let lang = LanguageName::from(String::new());
    let populated = PopulatedLayouts {
        tables: BTreeMap::new(),
        partials: FxHashMap::default(),
        visit_projects: Count::from(0_usize),
    };
    let group_named = BTreeMap::new();
    let loop_ctx = RuleLoopContext::<TestStore, (), DummyObserve> {
        file: &file,
        source_bytes: FileBytes::from(&b""[..]),
        syntax_rejected: Presence::Absent,
        language_name: &lang,
        initial_refusals: &initial_refusals,
        verdicts: &[],
        populated: &populated,
        group_named: &group_named,
    };
    let calls = std::sync::atomic::AtomicU32::new(0);
    let trees = crate::scan::service_test::fake_store::trees(Off);
    let nodes = RuleEvalService::new(
        InterruptRunner(
            &calls,
            ryo_operators::factory::new(Off, trees.lookup().clone()).prefix(),
        ),
        crate::scan::service_test::test_catalog(),
        ryo_symbols::factory::new(Off),
        crate::scan::service_test::fake_store::table(Off),
        trees.lookup().clone(),
        Off,
    );
    let (findings, counters, frontiers) = run_turns(nodes, &loop_ctx, &mut core);
    assert_eq!(calls.load(std::sync::atomic::Ordering::Relaxed), 0);
    assert_eq!(findings.rules.len(), 3_usize);
    assert_eq!(findings.rules[0].binding, init_place);
    assert_eq!(findings.rules[1].binding, cut_place);
    assert_eq!(findings.rules[2].binding, non_cut_place);
    for outcome in &findings.rules {
        assert!(matches!(
            outcome.answer,
            RuleAnswer::Refused(FileRefusal::Unbound(_))
        ));
    }
    assert_eq!(u64::from(counters.refused), 3_u64);
    assert_eq!(frontiers.len(), 1_usize);
    assert_eq!(frontiers[0].binding, cut_place);
    assert!(matches!(
        frontiers[0].kind,
        QueuedFrontierKind::Refused(FileRefusal::Unbound(_))
    ));
}

#[test]
fn carry_outcome_for_complete_partial_and_refused_frontiers() {
    use super::service::carry_outcome;
    use crate::scan::types::ScanOutcome;
    let partials = [PartialRead::catalog(
        ryo_relations::catalog::types::Relation::Function,
        crate::scan::errors::PartialCause::from("missing".to_owned()),
        ryo_relations::row_writer::types::Missing::Any,
    )];
    assert_eq!(carry_outcome(None, &[]), ScanOutcome::Complete);
    assert_eq!(carry_outcome(None, &partials), ScanOutcome::Partial);
    assert_eq!(
        carry_outcome(Some(&FileRefusal::IncompleteFill), &partials),
        ScanOutcome::Refused
    );
}

/// A second node factory that records the requested operation without running an operator.
struct RefusingNodes<'a, D, Prefix>(&'a std::cell::RefCell<Vec<&'static str>>, D, Prefix);
struct RefusingWorker<'a>(&'a std::cell::RefCell<Vec<&'static str>>);

impl<
    Prefix: PrefixServicePort,
    D: ryo_symbols::intern::interface::InternServicePort<Instruments = Off>,
> NodeFactoryServicePort<TestStore, Off> for RefusingNodes<'_, D, Prefix>
{
    type Prefix = Prefix;
    fn prefix(&self) -> &Self::Prefix {
        &self.2
    }
    fn child_rows<'a>(
        &self,
        _: &'a ryo_tree::tree_read::types::FileColumns,
        _: ryo_table::table::types::Position,
    ) -> impl Iterator<Item = ryo_table::table::types::Position> + 'a {
        self.0.borrow_mut().push("child_rows");
        std::iter::empty()
    }
    fn find_word(
        &self,
        words: &ryo_symbols::intern::types::Dictionary,
        key: ryo_symbols::lookup::types::TextBytes<'_>,
    ) -> ryo_symbols::lookup::types::TextLookup {
        self.1.find(words, key)
    }
    type Worker<'a, 'f, F, Loc>
        = RefusingWorker<'a>
    where
        Self: 'a,
        F: FactAccess + 'f,
        Loc: FnMut(ByteSpan, FileBytes<'_>) -> AnswerPlace + 'a,
        'f: 'a;
}

impl<
    'a,
    'f,
    F: FactAccess,
    Loc,
    D: ryo_symbols::intern::interface::InternServicePort<Instruments = Off>,
    Prefix: PrefixServicePort,
> NodeWorkerServicePort<'a, 'f, RefusingNodes<'_, D, Prefix>, TestStore, F, Loc, Off>
    for RefusingWorker<'a>
{
    fn new(
        factory: &'a RefusingNodes<'_, D, Prefix>,
        ctx: &'a NodeEvalContext<'a, TestStore>,
        _worker_group: &'a mut GroupWorkerState<TestStore>,
        lent: &'a mut Option<LentFile<'f, F>>,
        _locate: &'a mut Loc,
    ) -> Self {
        assert_eq!(ctx.file, FileId::from(0_u32));
        assert!(lent.is_none());
        Self(factory.0)
    }
}

impl RuleEvalServicePort<TestStore> for RefusingWorker<'_> {
    fn evaluate_cut_step(
        self,
        node: PlanNodeId,
        partials: &mut Vec<PartialRead>,
    ) -> Result<
        Option<
            MaterializedCut<
                <TestStore as ryo_table::pack_tables::interface::PackTablesServicePort>::Table,
            >,
        >,
        FileRefusal,
    > {
        assert_eq!(node, PlanNodeId::from(0_u32));
        assert_eq!(partials.len(), 0);
        self.0.borrow_mut().push("cut");
        Err(FileRefusal::Operator(OperatorFault::Interrupted))
    }
    fn evaluate_local_emit(
        self,
        request: LocalEmitRequest<'_>,
    ) -> Result<RuleAnswer<TestStore>, FileRefusal> {
        assert_eq!(request.emit_desc.node, PlanNodeId::from(0_u32));
        assert_eq!(request.partials, []);
        self.0.borrow_mut().push("local");
        Err(FileRefusal::Operator(OperatorFault::Interrupted))
    }
}

fn dispatch_program(local: BindingNumber, split: BindingNumber) -> BoundPrograms {
    let shape = Shape::from(vec![ShapeColumn {
        name: ColumnName::from("file".to_owned()),
        kind: CellKind::File,
    }]);
    let mut logical = ryo_operators::prepare::service::logical_program();
    let input = PlanInput::Relation(0_u32.into());
    ryo_operators::prepare::service::input(&mut logical, input, shape.clone());
    let base = OperatorCall::Base(0_u32.into());
    let inputs = [input];
    let node = ryo_operators::prepare::service::node(
        &mut logical,
        LogicalNode {
            call: &base,
            inputs: PlanInputList(&inputs),
            scope: StepScope::PerFile,
        },
    );
    let prepare = PrepareService::new(
        crate::scan::service_test::test_kernels(),
        ryo_symbols::factory::new(Off),
        Off,
    );
    let mut dict = ryo_symbols::factory::new(Off)
        .layer(&ryo_symbols::lookup::types::FrozenDictionary::default());
    let plan = prepare
        .prepare(&logical, &[], &mut dict)
        .expect("base operator");
    let split_cut = RuleCut::Split(Cut {
        steps: vec![StepScope::PerFile],
        crossing: vec![Crossing {
            step: StepNumber::from(0_usize),
            columns: ColumnSet(Box::new([ColumnNumber::from(0_u32)])),
            keys: Vec::new(),
            bound: CrossingBound::All,
            subject: SubjectScope::AllRows,
            shape,
        }],
        emit: StepScope::CrossFile,
    });
    let entry = |binding, ordinal, cut, crossings| BindEntry {
        rule: RuleOrdinal::from(ordinal),
        binding,
        result: Ok(BoundRule {
            emit: BoundEmit {
                node,
                subject: ColumnNumber::from(0_u32),
                key: Box::new([]),
            },
            cut,
            reads: RuleReads {
                filled: Box::new([]),
                declared: Box::new([]),
                tree: Box::new([]),
                hosted: Box::new([]),
            },
            crossings,
        }),
    };
    ryo_programs::bound_programs(
        plan,
        ryo_plan::lower::types::StepNodes::from(BTreeMap::from([
            (local, vec![node]),
            (split, vec![node]),
        ])),
        vec![ryo_programs::InputSource::Named(
            ryo_relations::description::types::RelationName::from("input".to_owned()),
        )],
        vec![
            entry(local, 0_u32, RuleCut::FileLocal, Box::new([])),
            entry(
                split,
                1_u32,
                split_cut,
                Box::new([BoundCrossing { keys: Box::new([]) }]),
            ),
        ],
    )
}

fn dispatch_group() -> PreparedGroup {
    let local = BindingNumber(Count::from(0_usize));
    let split = BindingNumber(Count::from(1_usize));
    let bound = dispatch_program(local, split);
    let mut crossings = crate::scan::concepts::crossing_origins::types::CrossingRegistry::default();
    crossings.register_binding(&bound, split);
    let mut screens = Screens::empty();
    screens.program.roots.push(NEED_EMPTY);
    let _old = screens.program.by_binding.insert(
        local,
        BindingWitnessPlan {
            rule: RuleOrdinal::from(0_u32),
            roots: Box::new([RootIndex(0)]),
            crossing_count: Count::from(0_usize),
            domain_roots: Box::new([]),
            filled_reads: Box::new([]),
            has_late_reads: Presence::Absent,
        },
    );
    screens.program.exact.push(RootCertificate {
        root: RootIndex(0),
        nodes: DOMAIN_EMPTY,
        guard: NEED_EMPTY,
        facts: Box::new([]),
        columns: Box::new([LocationColumn::File]),
    });
    PreparedGroup {
        bound,
        screens,
        dictionary: ryo_symbols::lookup::types::FrozenDictionary::default(),
        absent: AbsentWord::Missing,
        reserved_ids: Box::new([]),
        reserved: crate::scan::service_test::fake_store::table(Off)
            .reserved_words(CellWord::from(0_u64)),
        kind_words: WordSlice::default(),
        fixed_field_words: WordSlice::default(),
        text_kinds: Box::new([]),
        walk: LanguageWalkSnapshot::default(),
        place_to_binding: [
            (BindingPlace(local.0), local),
            (BindingPlace(split.0), split),
        ]
        .into_iter()
        .collect(),
        refusals: FxHashMap::default(),
        cut_places: [BindingPlace(split.0)].into_iter().collect(),
        crossings,
        upfront_index: UpfrontRelationIndex::default(),
        release_schedule: ReleaseSchedule::default(),
        requirement_bindings: Count::from(2_usize),
        requirement_programs: Count::from(1_usize),
    }
}

fn dispatch_turns(
    nodes: impl NodeFactoryServicePort<TestStore, Off>,
) -> (
    FileAnswers<TestStore>,
    ScanCounters,
    Vec<super::types::QueuedFrontier>,
) {
    let visit = dispatch_visit();
    let bindings = [0_u32, 1].map(|n| ScanBinding {
        load: Count::from(0_usize),
        rule: RuleOrdinal::from(n),
        slice: BindingSlice::Ordinary,
        hosted: Box::new([]),
        layout: BindingLayout::NoneNeeded,
        given: Box::new([]),
    });
    let key = GroupKey {
        load: Count::from(0_usize),
        language: FileLanguage::Unclaimed,
    };
    let frozen = FrozenScan::<EmptyHost> {
        bindings: &bindings,
        languages: &[],
        paths: &[SourcePath::from("a.src")],
        hosted: &[],
        catalog: CatalogSnapshot::capture(&CatalogService),
        groups: BTreeMap::from([(key, dispatch_group())]),
        target_languages: FxHashSet::default(),
        cut_bindings: [BindingPlace(Count::from(1_usize))].into_iter().collect(),
        open_counters: OpenCounters::default(),
    };
    let mut core = visit.open_core(&frozen, WorkerShare(Count::from(1_usize)), JobRules(&[]));
    let scratch = &mut core
        .groups
        .get_mut(&key)
        .expect("opened group")
        .screen_scratch;
    let _previous_mask = scratch.exact.insert(
        BindingNumber(Count::from(0_usize)),
        vec![WitnessBitMask::default()],
    );
    let _previous_absence = scratch
        .absent
        .insert(BindingNumber(Count::from(1_usize)), vec![Presence::Absent]);
    let observe = DummyObserve(ProjectSearchScope::Undeclared);
    let root = RootPath::from("/repo".to_owned());
    let rules =
        [(0_usize, 0_u32), (0, 1), (0, 2), (1, 3), (1, 4)].map(|(idx, request)| EnabledRule {
            binding: BindingPlace(Count::from(idx)),
            syntax: SyntaxGate::AnySyntax,
            rows: RowKeeping::OnePerKey,
            request: RequestPlace::from(request),
        });
    let file = make_empty_file(&rules, &observe, &[], &root);
    let loop_ctx = RuleLoopContext::<TestStore, (), DummyObserve> {
        file: &file,
        source_bytes: FileBytes::from(&b""[..]),
        syntax_rejected: Presence::Absent,
        language_name: &LanguageName::from("test".to_owned()),
        initial_refusals: &FxHashMap::default(),
        verdicts: &[
            Verdict::Skip,
            Verdict::ExactCandidate,
            Verdict::Run,
            Verdict::Absent,
            Verdict::Run,
        ],
        populated: &PopulatedLayouts {
            tables: BTreeMap::new(),
            partials: FxHashMap::default(),
            visit_projects: Count::from(0_usize),
        },
        group_named: &BTreeMap::new(),
    };
    run_turns(nodes, &loop_ctx, &mut core)
}

fn run_turns(
    nodes: impl NodeFactoryServicePort<TestStore, Off>,
    loop_ctx: &RuleLoopContext<'_, TestStore, (), DummyObserve>,
    core: &mut ScanScratchCore<
        '_,
        TestStore,
        impl ryo_tree::locate::interface::LocateServicePort,
        EmptyHost,
    >,
) -> (
    FileAnswers<TestStore>,
    ScanCounters,
    Vec<super::types::QueuedFrontier>,
) {
    let dispatch = RuleDispatchService::new(nodes, Off);
    let mut lent: Option<LentFile<'_, NoFactSource>> = None;
    let mut frontiers = Vec::new();
    let mut findings = FileAnswers::default();
    let mut counters = ScanCounters::default();
    let mut state = RuleDispatchState {
        shared: core.shared,
        groups: &mut core.groups,
        empty_tree: &core.empty_tree,
        reader_store: &core.reader_store,
        group_host_tables: &core.group_host_tables,
        empty_hosts: &core.empty_hosts,
        group_batches: &mut BTreeMap::new(),
        next_block: &mut CarriedBlock::from(0_u32),
        queued_frontiers: &mut frontiers,
        findings: &mut findings,
        counters: &mut counters,
    };
    let mut locate = |span, source: FileBytes<'_>| core.locator.place_span(span, source);
    for (idx, enabled) in loop_ctx.file.rules.rules.iter().enumerate() {
        super::factory::new(&dispatch, loop_ctx, &mut lent, &mut state, &mut locate)
            .evaluate_enabled_rule(Count::from(idx), enabled);
    }
    (findings, counters, frontiers)
}

fn check_dispatch(nodes: impl NodeFactoryServicePort<TestStore, Off>) {
    let (findings, counters, frontiers) = dispatch_turns(nodes);
    assert_eq!(u64::from(counters.skipped), 1);
    assert_eq!(u64::from(counters.certified), 1);
    assert_eq!(u64::from(counters.evaluated), 3);
    assert_eq!(u64::from(counters.refused), 2);
    assert_eq!(u64::from(counters.empty), 2);
    assert_eq!(u64::from(counters.productive), 0);
    assert_eq!(findings.rules.len(), 5);
    for idx in [0_usize, 1, 3] {
        assert!(
            matches!(&findings.rules[idx].answer, RuleAnswer::Empty{partial} if partial.is_empty())
        );
    }
    for idx in [2_usize, 4] {
        assert!(matches!(
            findings.rules[idx].answer,
            RuleAnswer::Refused(FileRefusal::Operator(OperatorFault::Interrupted))
        ));
    }
    assert_eq!(frontiers.len(), 2);
    assert_eq!(frontiers[0].request, RequestPlace::from(3_u32));
    assert!(matches!(
        frontiers[0].kind,
        QueuedFrontierKind::Empty { .. }
    ));
    assert_eq!(frontiers[1].request, RequestPlace::from(4_u32));
    assert!(matches!(
        frontiers[1].kind,
        QueuedFrontierKind::Refused(FileRefusal::Operator(OperatorFault::Interrupted))
    ));
}

#[test]
fn screened_rules_bypass_both_node_factories_and_each_outcome_is_counted_once() {
    let calls = std::sync::atomic::AtomicU32::new(0);
    let trees = crate::scan::service_test::fake_store::trees(Off);
    check_dispatch(RuleEvalService::new(
        InterruptRunner(
            &calls,
            ryo_operators::factory::new(Off, trees.lookup().clone()).prefix(),
        ),
        crate::scan::service_test::test_catalog(),
        ryo_symbols::factory::new(Off),
        crate::scan::service_test::fake_store::table(Off),
        trees.lookup().clone(),
        Off,
    ));
    assert_eq!(calls.load(std::sync::atomic::Ordering::Relaxed), 2);
    let recorded = std::cell::RefCell::default();
    check_dispatch(RefusingNodes(
        &recorded,
        ryo_symbols::factory::new(Off),
        ryo_operators::factory::new(Off, trees.lookup().clone()).prefix(),
    ));
    assert_eq!(recorded.into_inner(), ["local", "cut"]);
}
