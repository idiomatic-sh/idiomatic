//! Unit tests for `RuleDispatchService` and `flush_buffer_counts`.
use super::interface::RuleDispatchServicePort as _;
use super::service;
use crate::answers::interface::AnswersServicePort;
use crate::completeness::interface::CompletenessServicePort;
use crate::file_visit::{
    interface::FilePreparationServicePort as _, types::GroupPreparation,
};
use crate::scan::concepts::{
    catalog_snapshot, crossing_origins, file_inputs, file_relations, rule_eval, upfront_fill,
};
use crate::scan::service_test::{
    dictionaries, fake_store, graph, prepare_visit, test_prepare, worker, workers,
};
use crate::screen::concepts::compile::constants::{DOMAIN_EMPTY, NEED_EMPTY};
use crate::screen::interface::{ScreenCleanupServicePort, ScreenSessionServicePort};
use ryo_operators::file_run::interface::{FileRunServicePort, FileSessionServicePort};
use ryo_operators::prefix::types::PrefixResolution;
use ryo_operators::prepare::concepts::logical_program::interface::LogicalProgramServicePort as _;
use ryo_operators::prepare::interface::PrepareServicePort as _;
use ryo_operators::prepare::types::LogicalProgram;
use ryo_operators::run::interface::RunServicePort;
use ryo_operators::run::types::NodeTable;
use ryo_operators::stops::types::StopAnswer;
use ryo_symbols::lookup::types::TextCount;
use std::sync::Arc;

use super::service::{RuleDispatchService, carry_outcome};
use super::types::{
    PopulatedLayouts, QueuedFrontier, QueuedFrontierKind, RuleDispatchState, RuleLoopContext,
};
use crate::answers::types::AnswerPlace;
use crate::host_tables::interface::HostTablesServicePort;
use crate::host_tables::types::HostValue;
use crate::scan::concepts::crossing_origins::types::CrossingRegistry;
use crate::scan::concepts::fact_access::service_test::RefusingFile as NoFactSource;
use crate::scan::concepts::file_inputs::types::WordSlice;
use crate::scan::concepts::file_relations::types::LanguageWalkSnapshot;
use crate::file_visit::interface::FileVisitServicePort;
use crate::file_visit::types::{
    FilePreparation, FrozenScan, GroupKey, GroupWorkerState, PreparedGroup, ReleaseSchedule,
    ScanScratchCore, UpfrontRelationIndex,
};
use crate::scan::concepts::rule_eval::interface::{
    NodeFactoryServicePort, NodeWorkerServicePort, RuleEvalServicePort,
};
use crate::scan::concepts::rule_eval::types::{
    LentFile, LocalEmitRequest, MaterializedCut, NodeEvalContext,
};
use crate::scan::errors::{BindingRefusal, FileRefusal, PartialCause};
use crate::scan::service_test::fake_store::Store;
use crate::scan::types::AbsentWord;
use crate::scan::types::BindingPlace;
use crate::scan::types::CarriedBlock;
use crate::scan::types::FileAnswers;
use crate::scan::types::OpenCounters;
use crate::scan::types::PartialRead;
use crate::scan::types::RowKeeping;
use crate::scan::types::RuleAnswer;
use crate::scan::types::ScanCounters;
use crate::scan::types::{
    BindingLayout, EnabledRule, EnabledRules, ExecutablePermission, FileBytes, FileLanguage,
    FileRead, JobRules, ProjectNotes, RequestPlace, ScanBinding, ScanFile, ScanInputs, ScanOutcome,
    SelectionNumber, SyntaxGate,
};
use crate::screen::concepts::compile::types::{BindingWitnessPlan, RootCertificate, RootIndex};
use crate::screen::concepts::witness_run::types::WitnessBitMask;
use crate::screen::interface::{ScreenFileServicePort, ScreenServicePort as Screen};
use crate::screen::types::LocationColumn;
use crate::screen::types::{ScreenRequirements, ScreenScratch, ScreenTarget, Screens, Verdict};
use instrumentation::Off;
use rustc_hash::{FxHashMap, FxHashSet};
use ryo_language::author::types::FilePath;
use ryo_language::author::types::ObservedEntries;
use ryo_language::author::types::ObservedEntryState;
use ryo_language::author::types::ProjectSearchScope;
use ryo_language::author::types::RootPath;
use ryo_language::author::types::SourcePath;
use ryo_language::connection::concepts::facts::interface::FileFactsServicePort as FactAccess;
use ryo_language::connection::concepts::file_project::interface::FileProjectServicePort as FileProject;
use ryo_language::connection::types::LanguageNaming;
use ryo_operators::operator_catalog::errors::OperatorFault;
use ryo_operators::operator_catalog::types::OperatorCall;
use ryo_operators::prefix::interface::PrefixServicePort;
use ryo_operators::prepare::types::ColumnSet;
use ryo_operators::prepare::types::HostedNumber;
use ryo_operators::prepare::types::LogicalNode;
use ryo_operators::prepare::types::PlanInput;
use ryo_operators::prepare::types::PlanInputList;
use ryo_operators::prepare::types::PreparedProgram;
use ryo_operators::prepare::types::RuleOrdinal;
use ryo_operators::prepare::types::StepScope;
use ryo_operators::prepare::types::SubjectScope;
use ryo_operators::run::types::FileBuffers;
use ryo_operators::run::types::StepCount;
use ryo_operators::steps::types::PlanNodeId;
use ryo_operators::steps::types::StepNumber;
use ryo_operators::worker::interface::WorkerServicePort as _;
use ryo_plan::lower::types::{BindingNumber, BindingSlice, StepNodes};
use ryo_plan::partition::types::{Crossing, CrossingBound, Cut, RuleCut};
use ryo_programs::bind::interface::BindServicePort;
use ryo_programs::bind::types::BindEntry;
use ryo_programs::bind::types::BindRequest;
use ryo_programs::bind::types::BoundCrossing;
use ryo_programs::bind::types::BoundEmit;
use ryo_programs::bind::types::BoundPrograms;
use ryo_programs::bind::types::BoundRule;
use ryo_programs::bind::types::RuleReads;
use ryo_programs::load::types::Programs;
use ryo_relations::catalog::types::Relation;
use ryo_relations::cells::types::FileId;
use ryo_relations::description::types::LanguageName;
use ryo_relations::row_writer::types::Missing;
use ryo_symbols::intern::interface::InternServicePort;
use ryo_symbols::intern::types::Dictionary;
use ryo_symbols::lookup::types::{FrozenDictionary, TextBytes, TextLookup};
use ryo_table::pack_tables::interface::PackTablesServicePort;
use ryo_table::table::interface::TableServicePort as _;
use ryo_table::table::schema::{ColumnNumber, Shape};
use ryo_table::table::types::{
    ByteSpan, CellKind, CellWord, ColumnName, Count, Position, ShapeColumn,
};
use ryo_table::tables::interface::TablesServicePort as _;
use ryo_table::tables::types::WorkerShare;
use ryo_tree::locate::interface::LocateServicePort;
use ryo_tree::tree_read::types::{FileColumns, Presence};
use ryo_tree::trees::interface::TreesServicePort as _;
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::iter::Empty;
use std::path::Path;
use std::sync::atomic::{AtomicU32, Ordering};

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

struct EmptyBind;
impl BindServicePort for EmptyBind {
    fn bind(
        &self,
        _programs: &Programs,
        _request: BindRequest<'_>,
        _words: &mut Dictionary,
    ) -> BoundPrograms {
        BoundPrograms::from(ryo_programs::bind::types::BoundParts {
            plan: PreparedProgram::default(),
            nodes: StepNodes::from(BTreeMap::new()),
            inputs: Vec::new(),
            bindings: Vec::new(),
        })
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
        _words: &mut Dictionary,
    ) -> Screens {
        Screens::empty()
    }
    type Session<'a, F>
        = EmptyScreen
    where
        F: ScreenFileServicePort + 'a;
    type Cleanup<'a> = EmptyScreen;
}
impl<F> From<(&Self, &F, &mut ScreenScratch)> for EmptyScreen {
    fn from(_: (&Self, &F, &mut ScreenScratch)) -> Self {
        Self
    }
}
impl From<(&Self, &mut ScreenScratch)> for EmptyScreen {
    fn from(_: (&Self, &mut ScreenScratch)) -> Self {
        Self
    }
}
impl ScreenSessionServicePort for EmptyScreen {
    fn contents(&mut self, _: &Screens, _: &[BindingNumber], verdicts: &mut [Verdict]) {
        verdicts.fill(Verdict::Skip);
    }
    fn checks(&mut self, _: &Screens, _: &[BindingNumber], _: &mut [Verdict]) {}
}
impl ScreenCleanupServicePort for EmptyScreen {
    fn clear_ephemeral_words(&mut self, _: TextCount) {}
    fn end_file_and_shrink(&mut self) {}
}

struct Interrupt(Arc<AtomicU32>);
struct InterruptSession<'a, D>(&'a Interrupt, D);
impl FileRunServicePort for Interrupt {
    type Kit = Off;
    fn observer(&self) -> &Off {
        &Off
    }
    type Session<'a, D>
        = InterruptSession<'a, D>
    where
        D: FileSessionServicePort + 'a;
}
impl<'a, D> From<(&'a Interrupt, D)> for InterruptSession<'a, D> {
    fn from((policy, demand): (&'a Interrupt, D)) -> Self {
        Self(policy, demand)
    }
}
impl<D: FileSessionServicePort> FileSessionServicePort for InterruptSession<'_, D> {
    type Table = D::Table;
    fn run(&mut self, _: &PreparedProgram, _: PlanNodeId) -> Result<(), OperatorFault> {
        let _previous = self.0.0.fetch_add(1, Ordering::Relaxed);
        Err(OperatorFault::Interrupted)
    }
    fn as_of_excluding(
        &mut self,
        p: &PreparedProgram,
        n: PlanNodeId,
        files: &[CellWord],
    ) -> Result<(), OperatorFault> {
        self.1.as_of_excluding(p, n, files)
    }
    fn stopped(&mut self, p: &PreparedProgram, n: PlanNodeId) -> StopAnswer {
        self.1.stopped(p, n)
    }
    fn is_known_empty(&mut self, p: &PreparedProgram, n: PlanNodeId) -> Presence {
        self.1.is_known_empty(p, n)
    }
    fn try_materialize(
        &mut self,
        p: &PreparedProgram,
        n: PlanNodeId,
    ) -> Result<PrefixResolution<NodeTable<Self::Table>>, OperatorFault> {
        self.1.try_materialize(p, n)
    }
}
fn make_empty_file<'a>(rules: &'a [EnabledRule], root: &'a RootPath) -> ScanFile<'a> {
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
        project: ProjectNotes::Unwanted,
        executable: Ok(ExecutablePermission::NotExecutable),
        root,
    }
}

#[test]
fn flush_buffer_counts_accumulates_without_overwriting_prior_totals() {
    let factory = Store::default();
    let buffers = worker(factory.worker(WorkerShare(Count::from(1_usize))));
    let mut counters = ScanCounters {
        step_runs: StepCount::from(5_u64),
        nodes_made: StepCount::from(3_u64),
        ..ScanCounters::default()
    };
    service::flush_buffer_counts(&buffers, &mut counters);
    assert_eq!(counters.step_runs, StepCount::from(5_u64));
    assert_eq!(counters.nodes_made, StepCount::from(3_u64));
}

fn dispatch_visit(
    calls: Arc<AtomicU32>,
) -> impl FileVisitServicePort<Store, Locate = impl LocateServicePort> {
    let trees = fake_store::trees(Off);
    let hosts = file_relations::factory::new(dictionaries(Off), fake_store::table(Off), Off);
    let inputs = file_inputs::factory::new(hosts.clone(), trees.lookup().clone(), Off);
    let groups = GroupPreparation {
        catalog: catalog_snapshot::factory::new(graph::relations(Off), Off),
        upfront: upfront_fill::factory::new(inputs, Off),
        registrar: crossing_origins::factory::new(Off),
    };
    crate::file_visit::factory::new(
        FilePreparation {
            stores: Store::default(),
            bind: EmptyBind,
            prepare_screens: EmptyScreen,
        },
        trees.locate(),
        groups,
        graph::terms(Off),
        dictionaries(Off),
        fake_store::table(Off),
        hosts,
        move |store| {
            let prefix = workers::worker(Off, trees.lookup().clone()).prefix();
            let calls = calls.clone();
            workers::runner_with_sessions(store, Off, prefix, dictionaries(Off), move |_| {
                Interrupt(calls)
            })
        },
        Off,
    )
}
fn real_nodes() -> impl NodeFactoryServicePort<TestStore, Off> {
    let hosts = file_relations::factory::new(dictionaries(Off), fake_store::table(Off), Off);
    let inputs = file_inputs::factory::new(hosts, fake_store::trees(Off).lookup().clone(), Off);
    rule_eval::factory::new(
        crate::answers::factory::new(Off),
        crate::completeness::factory::new(Off),
        graph::operators(Off),
        inputs,
        Off,
    )
}
#[test]
fn evaluate_enabled_rule_records_initial_refusal_and_never_drops_slots() {
    let hosts: [EmptyHost; 0] = [];
    let calls = Arc::new(AtomicU32::new(0));
    let visit = dispatch_visit(calls.clone());
    let empty_prepared = prepare_visit(&visit, &hosts).share(ScanInputs {
        loads: &[],
        bindings: &[],
        languages: &[],
        targets: &[],
        paths: &[],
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
        catalog: crate::scan::concepts::catalog_snapshot::service_test::snapshot(),
        groups: BTreeMap::new(),
        target_languages: FxHashSet::default(),
        cut_bindings,
        open_counters: OpenCounters::default(),
    };
    let mut core = visit.open_core(&frozen, WorkerShare(Count::from(1_usize)), JobRules(&[]));
    let root = RootPath::from("/repo".to_owned());
    let enabled_rules =
        [(init_place, 0_u32), (cut_place, 3), (non_cut_place, 4)].map(|(binding, request)| {
            EnabledRule {
                binding,
                syntax: SyntaxGate::AnySyntax,
                rows: RowKeeping::OnePerKey,
                request: RequestPlace::from(request),
            }
        });
    let file = make_empty_file(&enabled_rules, &root);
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
    let loop_ctx = RuleLoopContext::<TestStore> {
        file: &file,
        source_bytes: FileBytes::from(&b""[..]),
        syntax_rejected: Presence::Absent,
        language_name: &lang,
        initial_refusals: &initial_refusals,
        verdicts: &[],
        populated: &populated,
        group_named: &group_named,
    };
    let nodes = real_nodes();
    let (findings, counters, frontiers) = run_turns(nodes, &loop_ctx, &mut core);
    assert_eq!(calls.load(Ordering::Relaxed), 0);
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
    let partials = [PartialRead::catalog(
        Relation::Function,
        PartialCause::from("missing".to_owned()),
        Missing::Any,
    )];
    assert_eq!(carry_outcome(None, &[]), ScanOutcome::Complete);
    assert_eq!(carry_outcome(None, &partials), ScanOutcome::Partial);
    assert_eq!(
        carry_outcome(Some(&FileRefusal::IncompleteFill), &partials),
        ScanOutcome::Refused
    );
}

/// A second node factory that records the requested operation without running an operator.
struct RefusingNodes<'a, D, C, A>(&'a RefCell<Vec<&'static str>>, D, C, A);
struct RefusingWorker<'a>(&'a RefCell<Vec<&'static str>>);

impl<C: CompletenessServicePort, A: AnswersServicePort, D: InternServicePort<Instruments = Off>>
    NodeFactoryServicePort<TestStore, Off> for RefusingNodes<'_, D, C, A>
{
    type Classifier = C;
    type Publisher = A;
    fn classifier(&self) -> &C {
        &self.2
    }
    fn publisher(&self) -> &A {
        &self.3
    }
    fn child_rows<'a>(
        &self,
        _: &'a FileColumns,
        _: Position,
    ) -> impl Iterator<Item = Position> + 'a {
        self.0.borrow_mut().push("child_rows");
        std::iter::empty()
    }
    fn find_word(&self, words: &Dictionary, key: TextBytes<'_>) -> TextLookup {
        self.1.find(words, key)
    }
    type Worker<'a, 'f, F, Loc, Exec: RunServicePort<TestStore> + 'a>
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
    D: InternServicePort<Instruments = Off>,
    C: CompletenessServicePort,
    A: AnswersServicePort,
    Exec: RunServicePort<TestStore>,
> NodeWorkerServicePort<'a, 'f, RefusingNodes<'_, D, C, A>, TestStore, F, Loc, Off, Exec>
    for RefusingWorker<'a>
{
    fn new(
        factory: &'a RefusingNodes<'_, D, C, A>,
        ctx: &'a NodeEvalContext<'a, TestStore>,
        _worker_group: &'a mut GroupWorkerState<TestStore, Exec>,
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
    ) -> Result<Option<MaterializedCut<<TestStore as PackTablesServicePort>::Table>>, FileRefusal>
    {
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
    let builder = ryo_operators::prepare::concepts::logical_program::factory::new(Off);
    let mut logical = LogicalProgram::default();
    let input = PlanInput::Relation(0_u32.into());
    builder.input(&mut logical, input, shape.clone());
    let base = OperatorCall::Base(0_u32.into());
    let inputs = [input];
    let node = builder.node(
        &mut logical,
        LogicalNode {
            call: &base,
            inputs: PlanInputList(&inputs),
            scope: StepScope::PerFile,
        },
    );
    let prepare = test_prepare();
    let mut dict = dictionaries(Off).layer(&FrozenDictionary::default());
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
    BoundPrograms::from(ryo_programs::bind::types::BoundParts {
        plan: plan,
        nodes: StepNodes::from(BTreeMap::from([(local, vec![node]), (split, vec![node])])),
        inputs: vec![ryo_programs::bind::types::InputSource::Named(
            ryo_relations::description::types::RelationName::from("input".to_owned()),
        )],
        bindings: vec![
            entry(local, 0_u32, RuleCut::FileLocal, Box::new([])),
            entry(
                split,
                1_u32,
                split_cut,
                Box::new([BoundCrossing { keys: Box::new([]) }]),
            ),
        ],
    })
}

fn dispatch_group() -> PreparedGroup {
    let local = BindingNumber(Count::from(0_usize));
    let split = BindingNumber(Count::from(1_usize));
    let bound = dispatch_program(local, split);
    let mut crossings = CrossingRegistry::default();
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
        dictionary: FrozenDictionary::default(),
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
    group: PreparedGroup,
    calls: Arc<AtomicU32>,
    nodes: impl NodeFactoryServicePort<TestStore, Off>,
) -> (FileAnswers<TestStore>, ScanCounters, Vec<QueuedFrontier>) {
    let visit = dispatch_visit(calls);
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
        catalog: crate::scan::concepts::catalog_snapshot::service_test::snapshot(),
        groups: BTreeMap::from([(key, group)]),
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
    let root = RootPath::from("/repo".to_owned());
    let rules =
        [(0_usize, 0_u32), (0, 1), (0, 2), (1, 3), (1, 4)].map(|(idx, request)| EnabledRule {
            binding: BindingPlace(Count::from(idx)),
            syntax: SyntaxGate::AnySyntax,
            rows: RowKeeping::OnePerKey,
            request: RequestPlace::from(request),
        });
    let file = make_empty_file(&rules, &root);
    let loop_ctx = RuleLoopContext::<TestStore> {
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
    loop_ctx: &RuleLoopContext<'_, TestStore>,
    core: &mut ScanScratchCore<
        '_,
        TestStore,
        impl LocateServicePort,
        EmptyHost,
        impl RunServicePort<Store>,
    >,
) -> (FileAnswers<TestStore>, ScanCounters, Vec<QueuedFrontier>) {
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

fn check_dispatch(calls: Arc<AtomicU32>, nodes: impl NodeFactoryServicePort<TestStore, Off>) {
    let (findings, counters, frontiers) = dispatch_turns(dispatch_group(), calls, nodes);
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
    let calls = Arc::new(AtomicU32::new(0));
    check_dispatch(calls.clone(), real_nodes());
    assert_eq!(calls.load(Ordering::Relaxed), 2);
    let recorded = RefCell::default();
    check_dispatch(
        calls.clone(),
        RefusingNodes(
            &recorded,
            dictionaries(Off),
            crate::completeness::factory::new(Off),
            crate::answers::factory::new(Off),
        ),
    );
    assert_eq!(recorded.into_inner(), ["local", "cut"]);
    assert_eq!(calls.load(Ordering::Relaxed), 2);
}

#[test]
fn missing_split_binding_counts_the_refusal_and_preserves_its_frontier() {
    let mut group = dispatch_group();
    let split = BindingPlace(Count::from(1_usize));
    let _old = group
        .place_to_binding
        .insert(split, BindingNumber(Count::from(99_usize)));
    let (findings, counters, frontiers) =
        dispatch_turns(group, Arc::new(AtomicU32::new(0)), real_nodes());
    // The local execution is interrupted. Both split requests lack the same binding,
    // including the one whose screening verdict alone cannot prove absence.
    assert_eq!(u64::from(counters.refused), 3);
    assert_eq!(findings.rules.len(), 5);
    assert!(matches!(
        findings.rules[2].answer,
        RuleAnswer::Refused(FileRefusal::Operator(OperatorFault::Interrupted))
    ));
    assert_eq!(frontiers.len(), 2);
    for (request, frontier) in [3_u32, 4].into_iter().zip(&frontiers) {
        assert!(matches!(
            findings.rules[usize::try_from(request).expect("fixture index")].answer,
            RuleAnswer::Refused(FileRefusal::Unbound(_))
        ));
        assert_eq!(frontier.request, RequestPlace::from(request));
        assert!(matches!(
            frontier.kind,
            QueuedFrontierKind::Refused(FileRefusal::Unbound(_))
        ));
    }
}
