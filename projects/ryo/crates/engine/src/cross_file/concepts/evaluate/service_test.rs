//! Unit tests for `EvaluateService` (`run_shard`, `publish_emit_answer`, budget checks, and
//! early last-reader table release).
use super::interface::EvaluateServicePort;
use super::interface::{PublishServicePort as _, ShardServicePort as _};
use super::service::EvaluateService;
use super::types::{EvaluationServices, MemoAdmissionGate, PublishRequest};
use crate::answers::interface::AnswersServicePort;
use crate::answers::types::RowKeeping;
use crate::answers::types::{AbsentWord, AnswerWordsIndex};
use crate::completeness::types::{IncompleteRead, IncompleteScope};
use crate::cross_file::concepts::evaluate::interface::ReadyEntryServicePort as _;
use crate::cross_file::concepts::evaluate::types::PartialPresence;
use crate::cross_file::concepts::evaluate::types::ReadyEntryInput;
use crate::cross_file::concepts::framing::interface::FramingServicePort;
use crate::cross_file::concepts::framing::types::{
    GroupMemos, RequestIndex, ShardData, ShardScratch, ShardTableCache, WorkEntry,
};
use crate::cross_file::concepts::joined::types::{
    BlockKey, FrontierSlotKey, JoinedHandovers, ShardPaths,
};
use crate::cross_file::concepts::last_reader::interface::{
    HandoverRetentionServicePort, LastReaderServicePort,
};
use crate::cross_file::concepts::last_reader::types::{
    ReaderItem, ReaderTracker, RepeatEligibility, RetainedSlot, WorkScope,
};
use crate::cross_file::concepts::readiness::interface::ReadinessServicePort;
use crate::cross_file::concepts::readiness::types::LocateCache;
use crate::cross_file::concepts::repeats::interface::RepeatsServicePort;
use crate::cross_file::concepts::repeats::types::{EvaluatedMemo, NodeReuseMemo};
use crate::cross_file::concepts::{framing, joined, last_reader, readiness, repeats};
use crate::cross_file::constants::MSG_MISSING_FRONTIER;
use crate::cross_file::errors::CrossFileError;
use crate::cross_file::types::OwnedCutFrontier;
use crate::cross_file::types::ProjectPopulationSlot;
use crate::cross_file::types::{
    CrossFileRequest, CrossFileRun, ProjectAuthority, ProjectInputs, ProjectRoot, RequestFile,
    ShardCount, ShardOrdinal,
};
use crate::host_tables::interface::HostTablesServicePort as HostTables;
use crate::rule_budget::interface::RuleBudgetServicePort;
use crate::rule_budget::types::BudgetCheck;
use crate::scan::types::{BindingLayout, BindingPlace, FileBytes, RuleAnswer, ScanBinding};
use crate::scan::types::{CarriedBlock, CarriedInput};
use crate::shard_spread::types::JobAnswers;
use crate::source_read::interface::SourceReadServicePort;
use crate::source_read::types::ProjectSource;
use core::sync::atomic::Ordering;
use ryo_operators::operator_catalog::errors::OperatorFault;
use ryo_operators::operator_catalog::types::{AntijoinArguments, OperatorCall, ProjectArguments};
use ryo_operators::prepare::concepts::logical_program::interface::LogicalProgramServicePort as _;
use ryo_operators::prepare::interface::PrepareServicePort as _;
use ryo_operators::prepare::types::{ColumnSet, LogicalProgram, PreparedProgram, SubjectScope};
use ryo_operators::steps::types::{RelationInput, StepNumber};
use ryo_operators::worker_frame::interface::WorkerFrameServicePort as _;
use ryo_operators::worker_write::interface::WorkerWriteServicePort as _;
use ryo_plan::expansion::types::{EmitSubject, PlanEmit, RuleEmit};
use ryo_plan::lower::types::{BindingSlice, Plan, PlannedRule};
use ryo_plan::partition::types::{Crossing, CrossingBound, Cut, RuleCut, RuleSlice};
use ryo_programs::load::types::{
    Admission, AdmittedRule, HostFiles, HostSlicing, InventoryNeed, LayoutUse, LoadEntry,
    ProgramParts, Programs,
};
use ryo_table::table::types::CellKind;

use crate::completeness::types::CompletenessParts;
use crate::host_tables::types::HostValue;
use crate::scan::errors::FileRefusal;
use crate::scan::service_test::fake_store::Store;
use crate::scan::types::RequestPlace;
use framing::types::FileSourceMap;
use instrumentation::{Instruments, MeasurementCount, Off, OutcomeName, PointName};
use rustc_hash::FxHashMap;
use ryo_language::author::types::FilePath;
use ryo_language::author::types::GivenProjectInventory;
use ryo_language::author::types::ObservedEntries;
use ryo_language::author::types::ObservedEntryState;
use ryo_language::author::types::ProjectSearchScope;
use ryo_language::author::types::RootPath;
use ryo_language::author::types::SourcePath;
use ryo_language::author::types::ToolMessage;
use ryo_language::connection::concepts::file_project::interface::FileProjectServicePort as FileProject;
use ryo_operators::prepare::types::HostedNumber;
use ryo_operators::prepare::types::InputNumber;
use ryo_operators::prepare::types::LogicalNode;
use ryo_operators::prepare::types::PlanInput;
use ryo_operators::prepare::types::PlanInputList;
use ryo_operators::prepare::types::RuleOrdinal;
use ryo_operators::prepare::types::StepScope;
use ryo_operators::steps::types::PlanNodeId;
use ryo_programs::bind::types::BoundEmit;
use ryo_relations::cells::types::FileId;
use ryo_symbols::intern::interface::InternServicePort as _;
use ryo_symbols::intern::types::Dictionary;
use ryo_symbols::lookup::types::{FrozenDictionary, TextId};
use ryo_table::pack_tables::interface::PackTablesServicePort as _;
use ryo_table::table::schema::{ColumnNumber, Shape};
use ryo_table::table::types::{CellWord, ColumnName, Count, PackedColumn, RowCount, ShapeColumn};
use ryo_table::table_write::interface::TableWriteServicePort as _;
use ryo_table::tables::interface::TablesServicePort as _;
use ryo_table::tables::types::WorkerShare;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;
use ryo_tree::trees::interface::TreesServicePort as _;
use std::collections::HashMap;
use std::iter::Empty;
use std::path::Path;
use std::sync::atomic::AtomicUsize;
use std::sync::{Arc, Mutex};

type TestStore = Store;

struct NoHost;
impl HostTables for NoHost {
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

struct StubObs(ProjectSearchScope);
impl FileProject for StubObs {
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

impl SourceReadServicePort for StubObs {
    fn read_bytes(&self, _path: SourcePath<'_>) -> ProjectSource {
        ProjectSource::Unavailable
    }
}

struct ConstBudget(Result<BudgetCheck, ToolMessage>);
impl RuleBudgetServicePort for ConstBudget {
    fn check(&self) -> Result<BudgetCheck, ToolMessage> {
        self.0.clone()
    }
}

#[test]
fn publish_emit_answer_returns_empty_when_emit_node_is_absent() {
    let factory = Arc::new(Store::default());
    let trees = crate::scan::service_test::fake_store::trees(Off);
    let svc = super::factory::new(
        services(Arc::clone(&factory)),
        CompletenessParts {
            runner: crate::scan::service_test::worker,
            operators: Arc::new(crate::scan::service_test::test_catalog()),
            classifier: crate::completeness::factory::new(Off),
        },
        trees.locate(),
        ConstBudget(Ok(BudgetCheck::Fits)),
        Off,
        crate::cross_file::service_test::dictionaries(Off),
        trees.clone(),
    );
    publish(&svc, trees.locate(), &factory);
}
fn publish<E>(service: &E, locate: E::Locate, factory: &Store)
where
    E: EvaluateServicePort<Store, Kit = Off>,
{
    let mut buffers =
        crate::scan::service_test::worker(factory.worker(WorkerShare(Count::from(1_usize))));
    let shape = Shape::from(vec![ShapeColumn {
        name: ColumnName::from("file".to_owned()),
        kind: CellKind::File,
    }]);
    let operations = ryo_operators::prepare::concepts::logical_program::factory::new(Off);
    let mut logical = LogicalProgram::default();
    let src = PlanInput::Supplied(InputNumber::from(0_usize));
    operations.input(&mut logical, src, shape);
    let call = OperatorCall::Project(ProjectArguments {
        from: 0_usize.into(),
        columns: vec![ColumnName::from("file".to_owned())],
    });
    let inputs = [src];
    let _id = operations.node(
        &mut logical,
        LogicalNode {
            call: &call,
            inputs: PlanInputList(&inputs),
            scope: StepScope::PerFile,
        },
    );
    let prepare = crate::scan::service_test::test_prepare();
    let mut words =
        crate::cross_file::service_test::dictionaries(Off).layer(&FrozenDictionary::default());
    let plan = prepare.prepare(&logical, &[], &mut words).expect("prepare");
    let emit = BoundEmit {
        node: PlanNodeId::from(0_u32),
        subject: ColumnNumber::from(0_u32),
        key: Box::new([]),
    };
    let file_sources = FxHashMap::default();
    let mut answer_words = AnswerWordsIndex::default();
    let empty_path_ids = FxHashMap::default();
    let shard_paths = ShardPaths::borrowing(&[], &empty_path_ids);
    let mut req = PublishRequest::<TestStore> {
        plan: &plan,
        emit: &emit,
        rows: RowKeeping::EveryRow,
        admitted_files: &[],
        absent_word: AbsentWord::Missing,
        admit_memo: MemoAdmissionGate::Skip,
        scope: WorkScope {
            binding: BindingPlace(Count::from(0_usize)),
            inventory: Count::from(0_usize),
            files: Count::from(0_usize),
        },
        carried_for_memo: &[],
        project_for_memo: &[],
        hosted_for_memo: &[],
        paths: &shard_paths,
        file_sources: &FileSourceMap(file_sources),
        words: &words,
        answer_words: &mut answer_words,
    };
    let mut locate_cache = LocateCache::new(locate, Off);
    let mut memo = EvaluatedMemo::<TestStore>::default();
    let obs = StubObs(ProjectSearchScope::default());
    let answer = E::Publish::from((service, (&mut buffers, &obs, &mut locate_cache)))
        .publish_emit_answer(&mut req, &mut memo)
        .expect("publish");
    assert!(matches!(answer, RuleAnswer::Empty { .. }));
}

fn single_work_entry(order: usize, rule: u32, request: u32) -> WorkEntry {
    WorkEntry {
        order: Count::from(order),
        request_index: RequestIndex(0_usize),
        request: RequestPlace::from(request),
        binding: BindingPlace(Count::from(0_usize)),
        rule: RuleOrdinal::from(rule),
        rows: RowKeeping::EveryRow,
        scope: WorkScope {
            binding: BindingPlace(Count::from(0_usize)),
            inventory: Count::from(0_usize),
            files: Count::from(0_usize),
        },
        repeat: RepeatEligibility::Single,
        project_slot: ProjectPopulationSlot::None,
    }
}

#[test]
fn run_shard_handles_over_budget_and_memory_read_error() {
    let progs = Programs::from(ProgramParts {
        symbols: FrozenDictionary::default(),
        absent: TextId::from(0_u32),
        catalogs: Vec::new(),
        rules: Vec::new(),
    });
    let root = RootPath::from("/repo".to_owned());
    let scope = ProjectSearchScope::Undeclared;
    let given = GivenProjectInventory::default();
    let obs = StubObs(scope.clone());
    let reqs = [CrossFileRequest::<NoHost, StubObs> {
        programs: &progs,
        request: RequestPlace::from(0_u32),
        inputs: ProjectInputs {
            root: &root,
            authority: ProjectAuthority::Given,
            root_check: ProjectRoot::Usable,
            inventory: &[],
            scope: &scope,
            given_inventory: &given,
        },
        observe: &obs,
        rules: &[],
        inventory_files: &[],
        files: &[],
        hosted: &[],
    }];
    let run = CrossFileRun {
        requests: &reqs,
        bindings: &[],
        registered_work: Count::from(1_usize),
    };
    let mut joined = JoinedHandovers::<TestStore> {
        words: crate::cross_file::service_test::dictionaries(Off)
            .layer(&FrozenDictionary::default()),
        paths: Vec::new(),
        path_ids: FxHashMap::default(),
        blocks: FxHashMap::default(),
        frontiers: FxHashMap::default(),
        dispatched_requests: Vec::new(),
        notes: FxHashMap::default(),
        manifests: FxHashMap::default(),
    };
    let shared = FrozenDictionary::default();
    let lr = last_reader::factory::new(Off);
    let retention = open_retention(&lr, ReaderTracker::default(), &mut joined);
    let groups = vec![vec![single_work_entry(0_usize, 0_u32, 0_u32)]];
    let stores = Arc::new(Store::default());
    let data = ShardData {
        run: &run,
        joined: &joined,
        shared_words: &shared,
        active_populations: &[],
        groups: &groups,
    };

    // Budget Exceeds -> RuleAnswer::Refused(FileRefusal::OverBudget)
    let trees = crate::scan::service_test::fake_store::trees(Off);
    let svc_exceeds = super::factory::new(
        services(Arc::clone(&stores)),
        CompletenessParts {
            runner: crate::scan::service_test::worker,
            operators: Arc::new(crate::scan::service_test::test_catalog()),
            classifier: crate::completeness::factory::new(Off),
        },
        trees.locate(),
        ConstBudget(Ok(BudgetCheck::Exceeds)),
        Off,
        crate::cross_file::service_test::dictionaries(Off),
        trees.clone(),
    );
    check(&svc_exceeds, &data, &retention, ExpectedFailure::OverBudget);
    // Budget Err -> CrossFileError::MemoryRead(original message)
    let svc_err = super::factory::new(
        services(stores),
        CompletenessParts {
            runner: crate::scan::service_test::worker,
            operators: Arc::new(crate::scan::service_test::test_catalog()),
            classifier: crate::completeness::factory::new(Off),
        },
        trees.locate(),
        ConstBudget(Err(ToolMessage::from("procfs unreadable".to_owned()))),
        Off,
        crate::cross_file::service_test::dictionaries(Off),
        trees,
    );
    check(
        &svc_err,
        &data,
        &retention,
        ExpectedFailure::Unreadable(ToolMessage::from("procfs unreadable".to_owned())),
    );
}

fn open_retention<'a, R>(
    service: &'a R,
    tracker: ReaderTracker,
    joined: &mut JoinedHandovers<TestStore>,
) -> R::Retention<'a, TestStore>
where
    R: LastReaderServicePort,
{
    R::Retention::from((
        service,
        tracker,
        std::mem::take(&mut joined.blocks),
        std::mem::take(&mut joined.frontiers),
    ))
}

enum ExpectedFailure {
    OverBudget,
    Unreadable(ToolMessage),
}
fn check<E, HRet>(
    service: &E,
    data: &ShardData<'_, TestStore, NoHost, StubObs>,
    retention: &HRet,
    budget: ExpectedFailure,
) where
    E: EvaluateServicePort<Store>,
    HRet: HandoverRetentionServicePort<TestStore>,
{
    match budget {
        ExpectedFailure::OverBudget => {
            let ans = Vec::from(
                E::Shard::from((service, data, retention))
                    .run_shard(ShardOrdinal::from(0_u32), ShardCount::from(1_u32))
                    .expect("exceeds is rule refusal"),
            );
            assert_eq!(ans.len(), 1_usize);
            assert_eq!(ans[0].rule, RuleOrdinal::from(0_u32));
            assert!(matches!(
                ans[0].answer,
                RuleAnswer::Refused(FileRefusal::OverBudget)
            ));
        }
        ExpectedFailure::Unreadable(message) => {
            assert_eq!(
                E::Shard::from((service, data, retention))
                    .run_shard(ShardOrdinal::from(0_u32), ShardCount::from(1_u32))
                    .err(),
                Some(CrossFileError::MemoryRead(message))
            );
        }
    }
}

struct ObserveReleaseBudget<'a, HRet> {
    retention: &'a HRet,
    block_key: BlockKey,
    frontier_key: FrontierSlotKey,
    snapshots: Arc<Mutex<Vec<(Count, Count, Count)>>>,
    calls: AtomicUsize,
}

impl<HRet> RuleBudgetServicePort for ObserveReleaseBudget<'_, HRet>
where
    HRet: HandoverRetentionServicePort<TestStore>,
{
    fn check(&self) -> Result<BudgetCheck, ToolMessage> {
        let mut guard = self.snapshots.lock().expect("lock snapshots");
        let idx = self.calls.fetch_add(1_usize, Ordering::Relaxed);
        guard.push((
            Count::from(idx),
            Count::from(usize::from(matches!(
                self.retention.block(self.block_key),
                RetainedSlot::Live(_)
            ))),
            Count::from(usize::from(matches!(
                self.retention.frontier(self.frontier_key),
                RetainedSlot::Live(_)
            ))),
        ));
        Ok(BudgetCheck::Exceeds)
    }
}

fn build_one_block_joined(stores: &Store) -> JoinedHandovers<TestStore> {
    let mut store = stores.worker(WorkerShare(Count::from(1_usize)));
    let shape = Shape::from(vec![ShapeColumn {
        name: ColumnName::from("file".to_owned()),
        kind: CellKind::File,
    }]);
    let prep = store.prepare(&shape);
    let mut wr = store.write(&prep, RowCount::from(1_usize));
    wr.row(&[CellWord::from(0_u64)]);
    let tbl = wr.finish();
    let packed = store
        .pack(&tbl, CellWord::from(0_u64), [PackedColumn::Original])
        .expect("pack");

    let mut joined = JoinedHandovers::<TestStore> {
        words: crate::cross_file::service_test::dictionaries(Off)
            .layer(&FrozenDictionary::default()),
        paths: Vec::new(),
        path_ids: FxHashMap::default(),
        blocks: FxHashMap::default(),
        frontiers: FxHashMap::default(),
        dispatched_requests: Vec::new(),
        notes: FxHashMap::default(),
        manifests: FxHashMap::default(),
    };
    let file0 = FileId::from(0_u32);
    let blk0 = CarriedBlock::from(0_u32);
    joined.extend([(
        BlockKey {
            file: file0,
            block: blk0,
        },
        packed,
    )]);
    joined.extend([(
        FrontierSlotKey {
            file: file0,
            binding: BindingPlace(Count::from(0_usize)),
            request: RequestPlace::from(0_u32),
        },
        Arc::new(OwnedCutFrontier::Rows {
            inputs: Box::from([CarriedInput::Block(blk0)]),
            partial: Box::new([]),
        }),
    )]);
    joined
}

fn build_release_tracker(inv: &[FilePath], joined: &JoinedHandovers<TestStore>) -> ReaderTracker {
    let file0 = FileId::from(0_u32);
    let items = [
        ReaderItem {
            binding: BindingPlace(Count::from(0_usize)),
            request: RequestPlace::from(0_u32),
            inventory: inv,
            files: inv,
            frontier_files: &[file0],
        },
        ReaderItem {
            binding: BindingPlace(Count::from(0_usize)),
            request: RequestPlace::from(1_u32),
            inventory: inv,
            files: inv,
            frontier_files: &[],
        },
    ];
    last_reader::factory::new(Off).count_readers(&items, joined)
}

#[test]
fn run_shard_releases_carried_tables_and_frontiers_before_run_ends() {
    let stores = Arc::new(Store::default());
    let mut joined = build_one_block_joined(&stores);
    let inv = [FilePath::from("a.txt".to_owned())];
    let tracker = build_release_tracker(&inv, &joined);
    assert_eq!(joined.live_block_count(), Count::from(1_usize));
    assert_eq!(joined.live_frontier_count(), Count::from(1_usize));
    let lr = last_reader::factory::new(Off);
    let retention = open_retention(&lr, tracker, &mut joined);
    let block_key = BlockKey {
        file: FileId::from(0_u32),
        block: CarriedBlock::from(0_u32),
    };
    let frontier_key = FrontierSlotKey {
        file: FileId::from(0_u32),
        binding: BindingPlace(Count::from(0_usize)),
        request: RequestPlace::from(0_u32),
    };

    let progs = Programs::from(ProgramParts {
        symbols: FrozenDictionary::default(),
        absent: TextId::from(0_u32),
        catalogs: Vec::new(),
        rules: Vec::new(),
    });
    let root = RootPath::from("/repo".to_owned());
    let scope = ProjectSearchScope::Undeclared;
    let given = GivenProjectInventory::default();
    let obs = StubObs(scope.clone());
    let reqs = [CrossFileRequest::<NoHost, StubObs> {
        programs: &progs,
        request: RequestPlace::from(0_u32),
        inputs: ProjectInputs {
            root: &root,
            authority: ProjectAuthority::Given,
            root_check: ProjectRoot::Usable,
            inventory: &inv,
            scope: &scope,
            given_inventory: &given,
        },
        observe: &obs,
        rules: &[],
        inventory_files: &[],
        files: &[],
        hosted: &[],
    }];
    let run = CrossFileRun {
        requests: &reqs,
        bindings: &[],
        registered_work: Count::from(2_usize),
    };
    let shared = FrozenDictionary::default();
    let groups = vec![vec![
        single_work_entry(0_usize, 0_u32, 0_u32),
        single_work_entry(1_usize, 1_u32, 1_u32),
    ]];
    let snapshots = Arc::new(Mutex::new(Vec::new()));
    let budget = ObserveReleaseBudget {
        retention: &retention,
        block_key,
        frontier_key,
        snapshots: Arc::clone(&snapshots),
        calls: AtomicUsize::new(0_usize),
    };
    let trees = crate::scan::service_test::fake_store::trees(Off);
    let svc = super::factory::new(
        services(stores),
        CompletenessParts {
            runner: crate::scan::service_test::worker,
            operators: Arc::new(crate::scan::service_test::test_catalog()),
            classifier: crate::completeness::factory::new(Off),
        },
        trees.locate(),
        budget,
        Off,
        crate::cross_file::service_test::dictionaries(Off),
        trees,
    );
    let data = ShardData {
        run: &run,
        joined: &joined,
        shared_words: &shared,
        active_populations: &[],
        groups: &groups,
    };
    assert_release_observations(&svc, &data, &retention, &snapshots, block_key, frontier_key);
}

fn assert_release_observations<E, HRet>(
    svc: &E,
    data: &ShardData<'_, Store, NoHost, StubObs>,
    retention: &HRet,
    snapshots: &Mutex<Vec<(Count, Count, Count)>>,
    block_key: BlockKey,
    frontier_key: FrontierSlotKey,
) where
    E: EvaluateServicePort<Store>,
    HRet: HandoverRetentionServicePort<Store>,
{
    let answers = Vec::from(run_one(svc, data, retention).expect("shard succeeds"));
    assert_eq!(answers.len(), 2_usize);

    let snaps = snapshots.lock().expect("lock snapshots");
    let expected = [
        (
            Count::from(0_usize),
            Count::from(1_usize),
            Count::from(1_usize),
        ),
        (
            Count::from(1_usize),
            Count::from(0_usize),
            Count::from(0_usize),
        ),
    ];
    assert_eq!(snaps.as_slice(), &expected);
    assert!(matches!(retention.block(block_key), RetainedSlot::Released));
    assert!(matches!(
        retention.frontier(frontier_key),
        RetainedSlot::Released
    ));
}

fn run_one<E, HRet>(
    service: &E,
    data: &ShardData<'_, Store, NoHost, StubObs>,
    retention: &HRet,
) -> Result<JobAnswers<<Store as Tables>::Answers>, CrossFileError>
where
    E: EvaluateServicePort<Store>,
    HRet: HandoverRetentionServicePort<Store>,
{
    E::Shard::from((service, data, retention))
        .run_shard(ShardOrdinal::from(0_u32), ShardCount::from(1_u32))
}
fn services(
    stores: Arc<Store>,
) -> EvaluationServices<
    Store,
    impl FramingServicePort<Off>,
    impl ReadinessServicePort,
    impl RepeatsServicePort,
    impl AnswersServicePort,
> {
    let catalog = Arc::new(crate::scan::service_test::catalog(Off));
    let dictionaries = crate::cross_file::service_test::dictionaries(Off);
    let operators = Arc::new(crate::scan::service_test::test_catalog());
    let framing = framing::factory::new(
        Arc::clone(&catalog),
        joined::factory::new(Arc::clone(&catalog), dictionaries.clone(), Off),
        readiness::factory::new(Arc::clone(&catalog), Arc::clone(&operators), Off),
        last_reader::factory::new(Off),
        crate::scan::concepts::file_relations::factory::new(
            dictionaries,
            crate::scan::service_test::fake_store::table(Off),
            Off,
        ),
        Off,
    );
    EvaluationServices {
        answers: crate::answers::factory::new(Off),
        stores,
        framing,
        readiness: readiness::factory::new(Arc::clone(&catalog), operators, Off),
        repeats: repeats::factory::new(catalog, Off),
    }
}

#[derive(Clone, Default)]
struct EvalWindowRecorder {
    points: Arc<Mutex<Vec<(&'static str, &'static str)>>>,
}

impl Instruments for EvalWindowRecorder {
    type Start = PointName;
    fn enter(&self, point: PointName) -> Self::Start {
        let name: &'static str = point.into();
        if let Ok(mut log) = self.points.lock() {
            log.push(("enter", name));
        }
        point
    }
    fn leave(&self, start: Self::Start, _counts: &[MeasurementCount]) {
        let name: &'static str = start.into();
        if let Ok(mut log) = self.points.lock() {
            log.push(("leave", name));
        }
    }
    fn outcome(&self, _point: PointName, _outcome: OutcomeName) {}
}

impl EvalWindowRecorder {
    fn balance(&self, target: &str) -> (usize, usize) {
        let log = self.points.lock().expect("lock log");
        let enters = log
            .iter()
            .filter(|&&(kind, name)| kind == "enter" && name == target)
            .count();
        let leaves = log
            .iter()
            .filter(|&&(kind, name)| kind == "leave" && name == target)
            .count();
        (enters, leaves)
    }
}

fn recorded_services(
    stores: Arc<Store>,
    recorder: &EvalWindowRecorder,
) -> EvaluationServices<
    Store,
    impl FramingServicePort<EvalWindowRecorder>,
    impl ReadinessServicePort,
    impl RepeatsServicePort,
    impl AnswersServicePort,
> {
    let catalog = Arc::new(crate::scan::service_test::catalog(Off));
    let dictionaries = crate::cross_file::service_test::dictionaries(Off);
    let operators = Arc::new(crate::scan::service_test::test_catalog());
    let framing = framing::factory::new(
        Arc::clone(&catalog),
        joined::factory::new(Arc::clone(&catalog), dictionaries.clone(), Off),
        readiness::factory::new(Arc::clone(&catalog), Arc::clone(&operators), Off),
        last_reader::factory::new(Off),
        crate::scan::concepts::file_relations::factory::new(
            dictionaries,
            crate::scan::service_test::fake_store::table(Off),
            Off,
        ),
        recorder.clone(),
    );
    EvaluationServices {
        answers: crate::answers::factory::new(Off),
        stores,
        framing,
        readiness: readiness::factory::new(Arc::clone(&catalog), operators, recorder.clone()),
        repeats: repeats::factory::new(catalog, recorder.clone()),
    }
}

#[test]
fn measurement_windows_close_cleanly_on_error_refusals() {
    let stores = Arc::new(Store::default());
    let trees = crate::scan::service_test::fake_store::trees(Off);
    let recorder = EvalWindowRecorder::default();
    let svc = EvaluateService::new(
        recorded_services(Arc::clone(&stores), &recorder),
        CompletenessParts {
            runner: crate::scan::service_test::worker,
            operators: Arc::new(crate::scan::service_test::test_catalog()),
            classifier: crate::completeness::factory::new(Off),
        },
        trees.locate(),
        ConstBudget(Ok(BudgetCheck::Fits)),
        recorder.clone(),
        crate::cross_file::service_test::dictionaries(recorder.clone()),
        trees.clone(),
    );
    check_window_balance_on_errors(
        &svc,
        crate::scan::service_test::worker,
        trees.locate(),
        &stores,
        &recorder,
    );
}

fn build_error_antijoin_fixture(
    dict: &mut Dictionary,
) -> (Shape, PlanNodeId, PreparedProgram, BoundEmit) {
    let shape = Shape::from(vec![
        ShapeColumn {
            name: ColumnName::from("file".to_owned()),
            kind: CellKind::File,
        },
        ShapeColumn {
            name: ColumnName::from("span".to_owned()),
            kind: CellKind::Span,
        },
    ]);
    let ops = ryo_operators::prepare::concepts::logical_program::factory::new(Off);
    let mut logical = LogicalProgram::default();
    let src = PlanInput::Relation(RelationInput::from(0_u32));
    ops.input(&mut logical, src, shape.clone());
    let base_call = OperatorCall::Base(RelationInput::from(0_u32));
    let base_inputs = [src];
    let base_left = ops.node(
        &mut logical,
        LogicalNode {
            call: &base_call,
            inputs: PlanInputList(&base_inputs),
            scope: StepScope::CrossFile,
        },
    );
    let base_right = ops.node(
        &mut logical,
        LogicalNode {
            call: &base_call,
            inputs: PlanInputList(&base_inputs),
            scope: StepScope::CrossFile,
        },
    );
    let antijoin_call = OperatorCall::Antijoin(AntijoinArguments {
        left: StepNumber::from(0_usize),
        right: StepNumber::from(1_usize),
        left_on: vec![ColumnName::from("file".to_owned())],
        right_on: vec![ColumnName::from("file".to_owned())],
    });
    let antijoin_inputs = [PlanInput::Node(base_left), PlanInput::Node(base_right)];
    let antijoin = ops.node(
        &mut logical,
        LogicalNode {
            call: &antijoin_call,
            inputs: PlanInputList(&antijoin_inputs),
            scope: StepScope::CrossFile,
        },
    );
    let plan = crate::scan::service_test::test_prepare()
        .prepare(&logical, &[], dict)
        .expect("prepare");
    let emit = BoundEmit {
        node: antijoin,
        subject: ColumnNumber::from(0_u32),
        key: Box::new([ColumnNumber::from(1_u32)]),
    };
    (shape, base_right, plan, emit)
}

fn check_window_balance_on_errors<E>(
    service: &E,
    runner: fn(Store) -> E::Worker,
    locate: E::Locate,
    stores: &Store,
    recorder: &EvalWindowRecorder,
) where
    E: EvaluateServicePort<Store, Kit = EvalWindowRecorder>,
    ShardScratch<'static, TestStore, E::Locate, EvalWindowRecorder, E::Worker>: Sized,
{
    let mut dict =
        crate::cross_file::service_test::dictionaries(Off).layer(&FrozenDictionary::default());
    let (shape, base, plan, emit) = build_error_antijoin_fixture(&mut dict);

    // 1. Trigger Err inside publish_emit_answer (`locate_emit_candidates` fails on reversed span).
    let mut buffers = (runner)(stores.worker(WorkerShare(Count::from(1_usize))));
    let prep = buffers.writes().prepare(&shape);
    let mut wr = buffers.writes().write(&prep, RowCount::from(1_usize));
    let reversed_span = (10_u64 << 32_u32) | 2_u64;
    wr.row(&[CellWord::from(0_u64), CellWord::from(reversed_span)]);
    let bad_table = wr.finish();
    buffers.seed(emit.node, bad_table);

    let file_sources = FxHashMap::default();
    let mut answer_words = AnswerWordsIndex::default();
    let empty_path_ids = FxHashMap::default();
    let shard_paths = ShardPaths::borrowing(&[], &empty_path_ids);
    let mut req = PublishRequest::<TestStore> {
        plan: &plan,
        emit: &emit,
        rows: RowKeeping::EveryRow,
        admitted_files: &[],
        absent_word: AbsentWord::Missing,
        admit_memo: MemoAdmissionGate::Skip,
        scope: WorkScope {
            binding: BindingPlace(Count::from(0_usize)),
            inventory: Count::from(0_usize),
            files: Count::from(0_usize),
        },
        carried_for_memo: &[],
        project_for_memo: &[],
        hosted_for_memo: &[],
        paths: &shard_paths,
        file_sources: &FileSourceMap(file_sources),
        words: &dict,
        answer_words: &mut answer_words,
    };
    let mut locate_cache = LocateCache::new(locate.clone(), recorder.clone());
    let mut memo = EvaluatedMemo::<TestStore>::default();
    let obs = StubObs(ProjectSearchScope::default());
    let publish_res = E::Publish::from((service, (&mut buffers, &obs, &mut locate_cache)))
        .publish_emit_answer(&mut req, &mut memo);
    let Err(FileRefusal::Answer(msg)) = publish_res else {
        panic!("reversed span must fail publish, got {publish_res:?}");
    };
    assert!(
        !msg.as_ref().is_empty(),
        "reversed span refusal message must be non-empty"
    );
    assert_eq!(recorder.balance("cross_file.evaluate.publish"), (1, 1));
    assert_eq!(recorder.balance("cross_file.locate"), (1, 1));

    let fresh_buffers = (runner)(stores.worker(WorkerShare(Count::from(1_usize))));
    check_ready_window_balance_on_errors(
        service,
        fresh_buffers,
        (dict, shape, base, plan),
        &obs,
        locate,
        recorder,
    );
}

fn build_single_rule_programs(plan: PreparedProgram) -> Programs {
    let ord = RuleOrdinal::from(0_u32);
    let mut indices = HashMap::new();
    let _prev = indices.insert(ord, Count::from(0_usize));
    let catalog = Plan {
        relations: Vec::new(),
        rules: vec![PlannedRule {
            rule: ord,
            steps: Vec::new(),
            emit: RuleEmit::Written(PlanEmit {
                step: StepNumber::from(2_usize),
                subject: EmitSubject::from("file".to_owned()),
                key: Vec::new(),
                subject_column: ColumnNumber::from(0_u32),
            }),
            cut: RuleCut::ProjectOnly,
            slice: RuleSlice::Unsliced,
            scopes: Vec::new(),
        }],
        unplanned: Vec::new(),
        indices,
    };
    Programs::from(ProgramParts {
        symbols: FrozenDictionary::default(),
        absent: TextId::from(0_u32),
        catalogs: vec![catalog],
        rules: vec![LoadEntry {
            rule: ord,
            result: Ok(AdmittedRule {
                plan,
                bases: Box::new([]),
                hosted: Box::new([]),
                admission: Admission {
                    file_cells: HostFiles::Unkeyed,
                    sliced_host: HostSlicing::Unsliced,
                    file_inventory: InventoryNeed::Unneeded,
                    layout: LayoutUse::Unproved,
                },
                coverage: Vec::new(),
            }),
        }],
    })
}

fn make_missing_split_cut(shape: Shape) -> RuleCut {
    RuleCut::Split(Cut {
        steps: vec![StepScope::PerFile, StepScope::CrossFile],
        crossing: vec![Crossing {
            step: StepNumber::from(0_usize),
            columns: ColumnSet(Box::new([ColumnNumber::from(0_u32)])),
            keys: Vec::new(),
            bound: CrossingBound::All,
            subject: SubjectScope::AllRows,
            shape,
        }],
        emit: StepScope::CrossFile,
    })
}

fn check_ready_window_balance_on_errors<E>(
    service: &E,
    buffers: E::Worker,
    fixture: (Dictionary, Shape, PlanNodeId, PreparedProgram),
    obs: &StubObs,
    locate: E::Locate,
    recorder: &EvalWindowRecorder,
) where
    E: EvaluateServicePort<Store, Kit = EvalWindowRecorder>,
{
    let (dict, shape, base, plan) = fixture;
    let progs = build_single_rule_programs(plan);
    let root = RootPath::from("/repo".to_owned());
    let scope = ProjectSearchScope::Undeclared;
    let given = GivenProjectInventory::default();
    let inv = [FilePath::from("a.txt".to_owned())];
    let cf_files = [RequestFile::Read {
        file: FileId::from(0_u32),
        path: SourcePath::from("a.txt"),
        bytes: FileBytes::from(&b"hi"[..]),
    }];
    let cf_req = CrossFileRequest::<NoHost, StubObs> {
        programs: &progs,
        request: RequestPlace::from(0_u32),
        inputs: ProjectInputs {
            root: &root,
            authority: ProjectAuthority::Given,
            root_check: ProjectRoot::Usable,
            inventory: &inv,
            scope: &scope,
            given_inventory: &given,
        },
        observe: obs,
        rules: &[],
        inventory_files: &[],
        files: &cf_files,
        hosted: &[],
    };
    let mut joined = JoinedHandovers::<TestStore>::with_words(dict);
    joined.paths.push(inv[0].clone());
    let _old = joined.path_ids.insert(inv[0].clone(), FileId::from(0_u32));
    let lr = last_reader::factory::new(Off);
    let retention = open_retention(&lr, ReaderTracker::default(), &mut joined);

    let entry = single_work_entry(0_usize, 0_u32, 0_u32);
    let binding_desc = ScanBinding {
        load: Count::from(0_usize),
        rule: RuleOrdinal::from(0_u32),
        slice: BindingSlice::Ordinary,
        hosted: Box::new([]),
        layout: BindingLayout::NoneNeeded,
        given: Box::new([]),
    };
    let cut_missing_frontier = make_missing_split_cut(shape);
    let mut scratch = ShardScratch {
        buffers,
        words: crate::cross_file::service_test::dictionaries(Off)
            .layer(&FrozenDictionary::default()),
        paths: ShardPaths::borrowing(&joined.paths, &joined.path_ids),
        answer_words: AnswerWordsIndex::default(),
        locate_cache: LocateCache::new(locate, recorder.clone()),
        table_cache: ShardTableCache::default(),
    };
    let ready_missing = ReadyEntryInput {
        joined: &joined,
        entry: &entry,
        req: &cf_req,
        binding: &binding_desc,
        cut: &cut_missing_frontier,
        population: None,
        skipped: &[],
        incomplete: &[],
        partial_presence: PartialPresence::Clean,
    };
    let mut memos = GroupMemos {
        evaluated: EvaluatedMemo::default(),
        reuse: NodeReuseMemo::from(Count::from(1_usize)),
    };
    let frame_err = E::Ready::from((service, (&ready_missing, &retention, &mut scratch)))
        .evaluate_ready_entry(&mut memos);
    let Err(FileRefusal::Project(missing_msg)) = frame_err else {
        panic!("missing split frontier must refuse with Project refusal, got {frame_err:?}");
    };
    assert_eq!(missing_msg.as_ref(), MSG_MISSING_FRONTIER);
    assert_eq!(recorder.balance("cross_file.evaluate.program"), (1, 1));

    let cut_uncut = RuleCut::ProjectOnly;
    let incomplete = [IncompleteRead {
        input: base,
        scope: IncompleteScope::File(FileId::from(0_u32)),
    }];
    let ready_uncertain = ReadyEntryInput {
        joined: &joined,
        entry: &entry,
        req: &cf_req,
        binding: &binding_desc,
        cut: &cut_uncut,
        population: None,
        skipped: &[],
        incomplete: &incomplete,
        partial_presence: PartialPresence::HasPartials,
    };
    let frame_restrict_err =
        E::Ready::from((service, (&ready_uncertain, &retention, &mut scratch)))
            .evaluate_ready_entry(&mut memos);
    assert!(matches!(
        frame_restrict_err,
        Err(FileRefusal::Operator(OperatorFault::MissingInput))
    ));
    assert_eq!(recorder.balance("cross_file.evaluate.setup"), (1, 1));
    assert_eq!(recorder.balance("cross_file.evaluate.frame"), (1, 1));
    assert_eq!(recorder.balance("cross_file.evaluate.program"), (2, 2));
}
