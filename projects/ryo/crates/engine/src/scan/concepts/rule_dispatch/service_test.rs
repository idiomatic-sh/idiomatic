//! Unit and contract tests for `RuleDispatchService` and external `RuleTurnServicePort` replacements.
use super::interface::{RuleDispatchServicePort, RuleTurnServicePort};
use super::types::{PopulatedLayouts, RuleDispatchState, RuleLoopContext};
use crate::answers::interface::AnswersServicePort;
use crate::answers::types::{AbsentWord, AnswerPlace, RowKeeping};
use crate::completeness::interface::CompletenessServicePort;
use crate::file_visit::interface::{
    FilePreparationServicePort as _, FileVisitServicePort, LanguageGroupsServicePort as _,
};
use crate::file_visit::types::{
    FilePreparation, FrozenScan, GroupKey, GroupPreparation, GroupWorkerState, PreparedGroup,
    ReleaseSchedule, ScanScratchCore, SharedHostTables, SharedScan, UpfrontRelationIndex,
    VocabularyResources,
};
use crate::host_tables::interface::HostTablesServicePort;
use crate::host_tables::types::HostValue;
use crate::scan::concepts::crossing_origins::interface::CrossingOriginsServicePort;
use crate::scan::concepts::crossing_origins::types::CrossingRegistry;
use crate::scan::concepts::fact_access::service_test::RefusingFile as NoFactSource;
use crate::scan::concepts::file_inputs::types::WordSlice;
use crate::scan::concepts::outcomes::types::{QueuedFrontier, QueuedFrontierKind};
use crate::scan::concepts::rule_eval::interface::{NodeEvalServicePort, RuleEvalServicePort};
use crate::scan::concepts::rule_eval::types::{
    CutStep, LentFileLoan, LocalEmitTarget, NodeEvalContext,
};
use crate::scan::concepts::{
    catalog_snapshot, crossing_origins, file_inputs, file_relations, outcomes, rule_eval,
    upfront_fill,
};
use crate::scan::errors::{BindingRefusal, FileRefusal, PartialCause};
use crate::scan::service_test;
use crate::scan::service_test::fake_store::{self, Store};
use crate::scan::service_test::{graph, workers};
use crate::scan::types::{
    BindingLayout, BindingPlace, CarriedBlock, EnabledRule, EnabledRules, ExecutablePermission,
    FileAnswers, FileBytes, FileLanguage, FileRead, JobRules, LanguageWalkSnapshot, OpenCounters,
    PartialRead, PartialRelation, ProjectNotes, RequestPlace, RuleAnswer, RuleOutcome, ScanBinding,
    ScanCounters, ScanFile, ScanInputs, ScanOutcome, SelectionNumber, SyntaxGate,
};
use crate::screen::concepts::compile::constants::{DOMAIN_EMPTY, NEED_EMPTY};
use crate::screen::concepts::compile::types::{BindingWitnessPlan, RootCertificate, RootIndex};
use crate::screen::concepts::exact::types::{ExactOutputColumn, LocationColumn};
use crate::screen::concepts::witness_run::types::WitnessBitMask;
use crate::screen::interface::{
    ScreenCleanupServicePort, ScreenFileServicePort, ScreenPreparationServicePort,
    ScreenServicePort as Screen, ScreenSessionServicePort,
};
use crate::screen::types::{
    ExactMaskRange, ScreenRequirements, ScreenScratch, ScreenTarget, Screens, Verdict,
};
use instrumentation::Off;
use rustc_hash::{FxHashMap, FxHashSet};
use ryo_language::author::types::{RootPath, SourcePath};
use ryo_language::connection::concepts::facts::interface::FileFactsServicePort as FactAccess;
use ryo_language::connection::concepts::source_words::interface::SourceWordsServicePort;
use ryo_language::connection::types::LanguageNaming;
use ryo_operators::file_run::interface::{FileRunServicePort, FileSessionServicePort};
use ryo_operators::operator_catalog::errors::OperatorFault;
use ryo_operators::operator_catalog::types::OperatorCall;
use ryo_operators::prefix::types::PrefixResolution;
use ryo_operators::prepare::concepts::logical_program::interface::LogicalProgramServicePort as _;
use ryo_operators::prepare::interface::PrepareServicePort as _;
use ryo_operators::prepare::types::{
    ColumnSet, HostedNumber, LogicalNode, LogicalProgram, PlanInput, PlanInputList,
    PreparedProgram, RuleOrdinal, StepScope, SubjectScope,
};
use ryo_operators::run::interface::RunServicePort;
use ryo_operators::run::types::{NodeTable, RunCounts, StepCount};
use ryo_operators::steps::types::{PlanNodeId, StepNumber};
use ryo_operators::stops::types::StopAnswer;
use ryo_operators::worker::interface::WorkerServicePort as _;
use ryo_plan::lower::types::{BindingNumber, BindingSlice, StepNodes};
use ryo_plan::partition::types::{Crossing, CrossingBound, Cut, RuleCut};
use ryo_programs::bind::interface::BindServicePort;
use ryo_programs::bind::types::{
    BindEntry, BindRequest, BoundCrossing, BoundEmit, BoundParts, BoundPrograms, BoundRule,
    InputSource, RuleReads,
};
use ryo_programs::load::types::Programs;
use ryo_relations::catalog::types::{NodeExtent, Relation};
use ryo_relations::cells::types::FileId;
use ryo_relations::description::types::{LanguageName, RelationName};
use ryo_relations::row_writer::types::Missing;
use ryo_symbols::intern::interface::InternServicePort;
use ryo_symbols::intern::types::Dictionary;
use ryo_symbols::lookup::types::{FrozenDictionary, TextBytes, TextCount, TextLookup};
use ryo_table::pack_tables::interface::PackTablesServicePort;
use ryo_table::table::interface::TableServicePort as _;
use ryo_table::table::schema::{ColumnNumber, Shape};
use ryo_table::table::types::{
    ByteSpan, CellKind, CellWord, ColumnName, Count, Position, ShapeColumn,
};
use ryo_table::tables::interface::TablesServicePort as _;
use ryo_table::tables::types::WorkerShare;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;
use ryo_tree::locate::interface::LocateServicePort;
use ryo_tree::locate::types::{Line, LineColumn, Place, PlaceBytes};
use ryo_tree::tree_read::types::{FileColumns, Presence};
use ryo_tree::trees::interface::TreesServicePort as _;
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::iter::Empty;
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};

type TestStore = Store;

struct EmptyHost;
impl HostTablesServicePort for EmptyHost {
    fn shapes(&self) -> &[Shape] {
        &[]
    }
    fn columns(
        &self,
        _host: HostedNumber,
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
        BoundPrograms::from(BoundParts {
            plan: PreparedProgram::default(),
            nodes: StepNodes::from(BTreeMap::new()),
            inputs: Vec::new(),
            bindings: Vec::new(),
        })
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
        = Self
    where
        F: ScreenFileServicePort + 'a;
    type Cleanup<'a> = Self;
}
impl<W> From<(&Self, &W)> for EmptyScreen {
    fn from(_: (&Self, &W)) -> Self {
        Self
    }
}
impl ScreenPreparationServicePort for EmptyScreen {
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
    fn run(&mut self, _program: &PreparedProgram, _node: PlanNodeId) -> Result<(), OperatorFault> {
        let _previous = self.0.0.fetch_add(1, Ordering::Relaxed);
        Err(OperatorFault::Interrupted)
    }
    fn as_of_excluding(
        &mut self,
        program: &PreparedProgram,
        node: PlanNodeId,
        excluded_files: &[CellWord],
    ) -> Result<(), OperatorFault> {
        self.1.as_of_excluding(program, node, excluded_files)
    }
    fn stopped(&mut self, program: &PreparedProgram, node: PlanNodeId) -> StopAnswer {
        self.1.stopped(program, node)
    }
    fn is_known_empty(&mut self, program: &PreparedProgram, node: PlanNodeId) -> Presence {
        self.1.is_known_empty(program, node)
    }
    fn try_materialize(
        &mut self,
        program: &PreparedProgram,
        node: PlanNodeId,
    ) -> Result<PrefixResolution<NodeTable<Self::Table>>, OperatorFault> {
        self.1.try_materialize(program, node)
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

fn check<D>(dispatch: &D, buffers: &impl RunServicePort<TestStore>)
where
    D: RuleDispatchServicePort<TestStore>,
{
    assert_eq!(
        Verdict::from((&[Verdict::Skip][..], Count::from(0_usize))),
        Verdict::Skip
    );
    assert_eq!(
        Verdict::from((&[Verdict::Skip][..], Count::from(4_usize))),
        Verdict::Run
    );
    assert_eq!(
        dispatch
            .origins()
            .extent_limit(&FileColumns::default(), NodeExtent::Own),
        Position::from(0_u32)
    );
    let before = buffers.counts();
    assert_eq!(before.step_runs, StepCount::from(0_u64));
    assert_eq!(before.nodes_made, StepCount::from(0_u64));
    let mut counters = ScanCounters {
        step_runs: StepCount::from(5_u64),
        nodes_made: StepCount::from(3_u64),
        ..ScanCounters::default()
    };
    counters += RunCounts {
        step_runs: StepCount::from(2_u64),
        nodes_made: StepCount::from(4_u64),
    };
    assert_eq!(counters.step_runs, StepCount::from(7_u64));
    assert_eq!(counters.nodes_made, StepCount::from(7_u64));
}

#[test]
fn record_run_counts_accumulates_without_overwriting_prior_totals() {
    let factory = Store::default();
    let buffers = service_test::worker(factory.worker(WorkerShare(Count::from(1_usize))));
    let dispatch = super::factory::new(
        real_nodes(),
        outcomes::factory::new(Off),
        crossing_origins::factory::new(Off),
        Off,
    );
    check(&dispatch, &buffers);
}

fn dispatch_visit(
    calls: Arc<AtomicU32>,
) -> impl FileVisitServicePort<Store, Locate = impl LocateServicePort> {
    let trees = fake_store::trees(Off);
    let hosts =
        file_relations::factory::new(service_test::dictionaries(Off), fake_store::table(Off), Off);
    let inputs = file_inputs::factory::new(
        hosts.clone(),
        trees.lookup().clone(),
        crate::demand::factory::new(Off),
        Off,
    );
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
        VocabularyResources {
            terms: graph::terms(Off),
            dictionaries: service_test::dictionaries(Off),
            table: fake_store::table(Off),
        },
        hosts,
        move |store| {
            let prefix = workers::worker(Off, trees.lookup().clone()).prefix();
            let calls = Arc::clone(&calls);
            workers::runner_with_sessions(
                store,
                Off,
                prefix,
                service_test::dictionaries(Off),
                move |_| Interrupt(calls),
            )
        },
        Off,
    )
}

fn real_nodes() -> impl RuleEvalServicePort<TestStore, Off> {
    let hosts =
        file_relations::factory::new(service_test::dictionaries(Off), fake_store::table(Off), Off);
    let inputs = file_inputs::factory::new(
        hosts,
        fake_store::trees(Off).lookup().clone(),
        crate::demand::factory::new(Off),
        Off,
    );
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
    let visit = dispatch_visit(Arc::clone(&calls));
    let empty_prepared = service_test::prepare_visit(&visit, &hosts).share_with_hosts(ScanInputs {
        loads: &[],
        bindings: &[],
        languages: &[],
        targets: &[],
        paths: &[],
    });
    assert!(empty_prepared.frozen.groups.is_empty());
    let init_place = BindingPlace(Count::from(0_usize));
    let cut_place = BindingPlace(Count::from(7_usize));
    let non_cut_place = BindingPlace(Count::from(8_usize));
    let mut cut_bindings = FxHashSet::default();
    let _inserted = cut_bindings.insert(cut_place);
    let frozen = FrozenScan {
        bindings: &[],
        vocabularies: Box::new([]),
        paths: &[],
        catalog: catalog_snapshot::service_test::snapshot(),
        groups: BTreeMap::new(),
        target_languages: FxHashSet::default(),
        cut_bindings,
        open_counters: OpenCounters::default(),
    };
    let shared = SharedScan {
        frozen,
        host_tables: SharedHostTables::default(),
    };
    let mut core =
        visit.open_core_with_hosts(&shared, WorkerShare(Count::from(1_usize)), JobRules(&[]));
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
    let dispatch = super::factory::new(
        real_nodes(),
        outcomes::factory::new(Off),
        crossing_origins::factory::new(Off),
        Off,
    );
    let (findings, counters, frontiers) = run_turns(&dispatch, &loop_ctx, &mut core);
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
    let partials = [PartialRead {
        relation: PartialRelation::Catalog(Relation::Function),
        cause: PartialCause::from("missing".to_owned()),
        lacking: Missing::Any,
    }];
    assert_eq!(ScanOutcome::from((None, &[][..])), ScanOutcome::Complete);
    assert_eq!(
        ScanOutcome::from((None, partials.as_slice())),
        ScanOutcome::Partial
    );
    assert_eq!(
        ScanOutcome::from((Some(&FileRefusal::IncompleteFill), partials.as_slice())),
        ScanOutcome::Refused
    );
}

/// External [`RuleDispatchServicePort`] + [`RuleTurnServicePort`] replacement proving an
/// independent caller implementation drives scoped turns without touching [`RuleDispatchService`].
struct ExternalDispatch<O, E> {
    origins: O,
    eval: E,
    turns_seen: RefCell<Vec<(Count, BindingPlace)>>,
}

struct ExternalTurn<'a, 'data, 'state, 'scan, O, E, Exec: RunServicePort<TestStore>> {
    dispatch: &'a ExternalDispatch<O, E>,
    loop_ctx: &'a RuleLoopContext<'data, TestStore>,
    state: &'a mut RuleDispatchState<'state, 'scan, TestStore, Exec>,
}

impl<O: CrossingOriginsServicePort, E: RuleEvalServicePort<TestStore, Off>>
    RuleDispatchServicePort<TestStore> for ExternalDispatch<O, E>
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
        = ExternalTurn<'a, 'data, 'state, 'scan, O, E, Exec>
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
        &'a ExternalDispatch<O, E>,
        &'a RuleLoopContext<'data, TestStore>,
        &'a mut LentFileLoan<'f, F>,
        &'a mut RuleDispatchState<'state, 'scan, TestStore, Exec>,
        &'a mut Loc,
    )> for ExternalTurn<'a, 'data, 'state, 'scan, O, E, Exec>
where
    F: FactAccess,
    Exec: RunServicePort<TestStore>,
{
    fn from(
        (dispatch, loop_ctx, _lent, state, _locate): (
            &'a ExternalDispatch<O, E>,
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

impl<O, E, Exec> RuleTurnServicePort for ExternalTurn<'_, '_, '_, '_, O, E, Exec>
where
    Exec: RunServicePort<TestStore>,
{
    fn evaluate_enabled_rule(self, rule_idx: Count, enabled: &EnabledRule) {
        self.dispatch
            .turns_seen
            .borrow_mut()
            .push((rule_idx, enabled.binding));
        let answer = if self.loop_ctx.syntax_rejected == Presence::Present {
            RuleAnswer::SyntaxRejected
        } else {
            RuleAnswer::Empty {
                partial: Vec::new(),
            }
        };
        self.state.findings.rules.push(RuleOutcome {
            binding: enabled.binding,
            answer,
        });
    }
}

#[test]
fn external_replacement_drives_scoped_dispatch_turn_contract() {
    let factory = Store::default();
    let buffers = service_test::worker(factory.worker(WorkerShare(Count::from(1_usize))));
    let external = ExternalDispatch {
        origins: crossing_origins::factory::new(Off),
        eval: real_nodes(),
        turns_seen: RefCell::default(),
    };
    check(&external, &buffers);

    let calls = Arc::new(AtomicU32::new(0));
    let visit = dispatch_visit(calls);
    let frozen = FrozenScan {
        bindings: &[],
        vocabularies: Box::new([]),
        paths: &[],
        catalog: catalog_snapshot::service_test::snapshot(),
        groups: BTreeMap::new(),
        target_languages: FxHashSet::default(),
        cut_bindings: FxHashSet::default(),
        open_counters: OpenCounters::default(),
    };
    let shared = SharedScan {
        frozen,
        host_tables: SharedHostTables::default(),
    };
    let mut core =
        visit.open_core_with_hosts(&shared, WorkerShare(Count::from(1_usize)), JobRules(&[]));
    let root = RootPath::from("/repo".to_owned());
    let rules = [
        EnabledRule {
            binding: BindingPlace(Count::from(2_usize)),
            syntax: SyntaxGate::AnySyntax,
            rows: RowKeeping::OnePerKey,
            request: RequestPlace::from(0_u32),
        },
        EnabledRule {
            binding: BindingPlace(Count::from(5_usize)),
            syntax: SyntaxGate::AnySyntax,
            rows: RowKeeping::OnePerKey,
            request: RequestPlace::from(1_u32),
        },
    ];
    let file = make_empty_file(&rules, &root);
    let loop_ctx = RuleLoopContext::<TestStore> {
        file: &file,
        source_bytes: FileBytes::from(&b""[..]),
        syntax_rejected: Presence::Absent,
        language_name: &LanguageName::from(String::new()),
        initial_refusals: &FxHashMap::default(),
        verdicts: &[Verdict::Run, Verdict::Skip],
        populated: &PopulatedLayouts {
            tables: BTreeMap::new(),
            partials: FxHashMap::default(),
            visit_projects: Count::from(0_usize),
        },
        group_named: &BTreeMap::new(),
    };
    let (findings, _, frontiers) = run_turns(&external, &loop_ctx, &mut core);
    assert!(frontiers.is_empty());
    assert_eq!(findings.rules.len(), 2_usize);
    assert_eq!(
        *external.turns_seen.borrow(),
        vec![
            (Count::from(0_usize), BindingPlace(Count::from(2_usize))),
            (Count::from(1_usize), BindingPlace(Count::from(5_usize))),
        ]
    );
}

/// A second node evaluator that records the requested operation without running an operator.
struct RefusingNodes<'a, D, C, A, T>(&'a RefCell<Vec<&'static str>>, D, C, A, T);
struct RefusingWorker<'a>(&'a RefCell<Vec<&'static str>>);

impl<
    C: CompletenessServicePort,
    A: AnswersServicePort,
    D: InternServicePort<Instruments = Off>,
    T: ryo_tree::tree_lookup::interface::TreeLookupServicePort,
> RuleEvalServicePort<TestStore, Off> for RefusingNodes<'_, D, C, A, T>
{
    type Classifier = C;
    type Publisher = A;
    type TreeLookup = T;
    fn classifier(&self) -> &C {
        &self.2
    }
    fn publisher(&self) -> &A {
        &self.3
    }
    fn tree_lookup(&self) -> &T {
        &self.4
    }
    fn child_rows<'a>(
        &self,
        _tree: &'a FileColumns,
        _parent: Position,
    ) -> impl Iterator<Item = Position> + 'a {
        self.0.borrow_mut().push("child_rows");
        std::iter::empty()
    }
    fn find_word(&self, words: &Dictionary, key: TextBytes<'_>) -> TextLookup {
        self.1.find(words, key)
    }
    type Worker<'a, 'f, F, Loc, Exec>
        = RefusingWorker<'a>
    where
        Self: 'a,
        F: FactAccess + 'f,
        Loc: FnMut(ByteSpan, FileBytes<'_>) -> AnswerPlace + 'a,
        Exec: RunServicePort<TestStore> + 'a,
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
    T: ryo_tree::tree_lookup::interface::TreeLookupServicePort,
    Exec: RunServicePort<TestStore>,
>
    From<(
        &'a RefusingNodes<'_, D, C, A, T>,
        &'a NodeEvalContext<'a, TestStore, <TestStore as PackTablesServicePort>::Table>,
        &'a mut GroupWorkerState<TestStore, Exec>,
        &'a mut LentFileLoan<'f, F>,
        &'a mut Loc,
    )> for RefusingWorker<'a>
{
    fn from(
        (factory, ctx, _worker_group, lent, _locate): (
            &'a RefusingNodes<'_, D, C, A, T>,
            &'a NodeEvalContext<'a, TestStore, <TestStore as PackTablesServicePort>::Table>,
            &'a mut GroupWorkerState<TestStore, Exec>,
            &'a mut LentFileLoan<'f, F>,
            &'a mut Loc,
        ),
    ) -> Self {
        assert_eq!(ctx.file, FileId::from(0_u32));
        assert!(matches!(lent, LentFileLoan::Absent));
        Self(factory.0)
    }
}

impl NodeEvalServicePort<TestStore> for RefusingWorker<'_> {
    fn evaluate_cut_step(
        self,
        node: PlanNodeId,
        partials: &mut Vec<PartialRead>,
    ) -> Result<CutStep<<TestStore as PackTablesServicePort>::Table>, FileRefusal> {
        assert_eq!(node, PlanNodeId::from(0_u32));
        assert_eq!(partials.len(), 0);
        self.0.borrow_mut().push("cut");
        Err(FileRefusal::Operator(OperatorFault::Interrupted))
    }
    fn evaluate_local_emit(
        self,
        target: LocalEmitTarget<'_>,
        partials: Vec<PartialRead>,
    ) -> Result<RuleAnswer<<TestStore as Tables>::Answers>, FileRefusal> {
        assert_eq!(target.emit_desc.node, PlanNodeId::from(0_u32));
        assert_eq!(partials, []);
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
    let prepare = service_test::test_prepare();
    let mut dict = service_test::dictionaries(Off).layer(&FrozenDictionary::default());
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
    BoundPrograms::from(BoundParts {
        plan,
        nodes: StepNodes::from(BTreeMap::from([(local, vec![node]), (split, vec![node])])),
        inputs: vec![InputSource::Named(RelationName::from("input".to_owned()))],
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
    crossing_origins::factory::new(Off).register(&mut crossings, &bound, split);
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
        columns: Box::new([ExactOutputColumn::Location(LocationColumn::File)]),
        location_columns: Some(Box::new([LocationColumn::File])),
        distinct: Presence::Absent,
    });
    PreparedGroup {
        bound,
        screens,
        dictionary: FrozenDictionary::default(),
        absent: AbsentWord::Missing,
        reserved_ids: Box::new([]),
        reserved: fake_store::table(Off).reserved_words(CellWord::from(0_u64)),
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
    nodes: impl RuleEvalServicePort<TestStore, Off>,
) -> (
    FileAnswers<<TestStore as Tables>::Answers>,
    ScanCounters,
    Vec<QueuedFrontier>,
) {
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
    let frozen = FrozenScan {
        bindings: &bindings,
        vocabularies: Box::new([]),
        paths: &[SourcePath::from("a.src")],
        catalog: catalog_snapshot::service_test::snapshot(),
        groups: BTreeMap::from([(key, group)]),
        target_languages: FxHashSet::default(),
        cut_bindings: [BindingPlace(Count::from(1_usize))].into_iter().collect(),
        open_counters: OpenCounters::default(),
    };
    let shared = SharedScan {
        frozen,
        host_tables: SharedHostTables::default(),
    };
    let mut core =
        visit.open_core_with_hosts(&shared, WorkerShare(Count::from(1_usize)), JobRules(&[]));
    open_unclaimed_group(&visit, &mut core);
    let scratch = &mut core
        .groups
        .get_mut(&key)
        .expect("opened group")
        .screen_scratch;
    scratch.exact_masks.push(WitnessBitMask::default());
    scratch.exact_masks_len = Count::from(1_usize);
    let _previous_mask = scratch.exact.insert(
        BindingNumber(Count::from(0_usize)),
        ExactMaskRange {
            start: Count::from(0_usize),
            end: Count::from(1_usize),
        },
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
    let dispatch = super::factory::new(
        nodes,
        outcomes::factory::new(Off),
        crossing_origins::factory::new(Off),
        Off,
    );
    run_turns(&dispatch, &loop_ctx, &mut core)
}

fn open_unclaimed_group<'s, V>(
    visit: &'s V,
    core: &mut ScanScratchCore<'s, TestStore, V::Locate, V::Worker>,
) where
    V: FileVisitServicePort<Store>,
{
    V::LanguageOpener::from((visit, core)).ensure_language_groups_opened(FileLanguage::Unclaimed);
}

fn run_turns<D>(
    dispatch: &D,
    loop_ctx: &RuleLoopContext<'_, TestStore>,
    core: &mut ScanScratchCore<'_, TestStore, impl LocateServicePort, impl RunServicePort<Store>>,
) -> (
    FileAnswers<<TestStore as Tables>::Answers>,
    ScanCounters,
    Vec<QueuedFrontier>,
)
where
    D: RuleDispatchServicePort<TestStore>,
{
    let mut lent: LentFileLoan<'_, NoFactSource> = LentFileLoan::Absent;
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
    let mut locate = |span: ByteSpan, source: FileBytes<'_>| {
        let raw: &[u8] = source.into();
        let end = usize::try_from(u32::from(span.end)).unwrap_or(usize::MAX);
        if end <= raw.len()
            && let Place::At { line, column } = core
                .locator
                .locator
                .place_of(PlaceBytes::from(raw), span.start)
        {
            AnswerPlace { line, column }
        } else {
            AnswerPlace {
                line: Line::from(0_u32),
                column: LineColumn::from(0_u32),
            }
        }
    };
    for (idx, enabled) in loop_ctx.file.rules.rules.iter().enumerate() {
        D::Turn::from((dispatch, loop_ctx, &mut lent, &mut state, &mut locate))
            .evaluate_enabled_rule(Count::from(idx), enabled);
    }
    (findings, counters, frontiers)
}

fn check_dispatch(calls: Arc<AtomicU32>, nodes: impl RuleEvalServicePort<TestStore, Off>) {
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
    check_dispatch(Arc::clone(&calls), real_nodes());
    assert_eq!(calls.load(Ordering::Relaxed), 2);
    let recorded = RefCell::default();
    check_dispatch(
        Arc::clone(&calls),
        RefusingNodes(
            &recorded,
            service_test::dictionaries(Off),
            crate::completeness::factory::new(Off),
            crate::answers::factory::new(Off),
            service_test::trees(Off).lookup().clone(),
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
