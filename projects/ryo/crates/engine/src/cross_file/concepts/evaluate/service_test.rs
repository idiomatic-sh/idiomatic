//! Unit tests for `EvaluateService` (`run_shard`, `publish_emit_answer`, budget checks, and
//! early last-reader table release).
use super::interface::EvaluateServicePort;
use super::types::{EvaluationServices, MemoAdmissionGate, PublishRequest};
use crate::cross_file::concepts::framing::interface::FramingServicePort;
use crate::cross_file::concepts::framing::types::{RequestIndex, ShardData, WorkEntry};
use crate::cross_file::concepts::joined::types::{
    BlockKey, FrontierSlotKey, JoinedHandovers, OwnedCutFrontier, ShardPaths,
};
use crate::cross_file::concepts::last_reader::interface::LastReaderServicePort;
use crate::cross_file::concepts::last_reader::types::{
    ReaderItem, ReaderTracker, RepeatEligibility, WorkScope,
};
use crate::cross_file::concepts::population::types::ProjectPopulationSlot;
use crate::cross_file::concepts::readiness::interface::ReadinessServicePort;
use crate::cross_file::concepts::readiness::types::LocateCache;
use crate::cross_file::concepts::repeats::interface::RepeatsServicePort;
use crate::cross_file::concepts::repeats::types::EvaluatedMemo;
use crate::cross_file::concepts::{framing, joined, last_reader, readiness, repeats};
use crate::cross_file::errors::CrossFileError;
use crate::cross_file::types::{
    CrossFileRequest, CrossFileRun, ProjectAuthority, ProjectInputs, ProjectRoot, ShardCount,
    ShardOrdinal,
};
use crate::host_tables::interface::HostTablesServicePort as HostTables;
use crate::rule_budget::interface::RuleBudgetServicePort;
use crate::rule_budget::types::BudgetCheck;
use crate::answers::types::AnswerWords;
use crate::scan::concepts::crossing_origins::types::{CarriedBlock, CarriedInput};
use crate::scan::types::{AbsentWord, RowKeeping};
use crate::scan::types::{BindingPlace, RuleAnswer};
use crate::source_read::interface::SourceReadServicePort;
use crate::source_read::types::ProjectSource;

use crate::scan::errors::FileRefusal;
use crate::scan::service_test::fake_store::Store;
use crate::scan::types::RequestPlace;
use crate::CompletenessParts;
use crate::host_tables::types::HostValue;
use instrumentation::Off;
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
use ryo_operators::Prepare as _;
use ryo_operators::Run;
use ryo_operators::file_resources::interface::FileResourcesServicePort as Resources;
use ryo_operators::operator_catalog::errors::OperatorFault;
use ryo_operators::operator_catalog::types::OperatorCall;
use ryo_operators::operator_catalog::types::ProjectArguments;
use ryo_operators::plan_inputs::interface::PlanInputsServicePort as PlanInputs;
use ryo_operators::prefix::interface::PrefixServicePort;
use ryo_operators::prepare::types::HostedNumber;
use ryo_operators::prepare::types::InputNumber;
use ryo_operators::prepare::types::LogicalNode;
use ryo_operators::prepare::types::PlanInput;
use ryo_operators::prepare::types::PlanInputList;
use ryo_operators::prepare::types::PreparedProgram;
use ryo_operators::prepare::types::RuleOrdinal;
use ryo_operators::prepare::types::StepScope;
use ryo_operators::run::types::FileBuffers;
use ryo_operators::steps::types::PlanNodeId;
use ryo_operators::worker::interface::WorkerServicePort as _;
use ryo_programs::bind::types::BoundEmit;
use ryo_relations::CatalogService;
use ryo_relations::cells::types::FileId;
use ryo_symbols::intern::interface::InternServicePort as _;
use ryo_symbols::lookup::types::{FrozenDictionary, TextId};
use ryo_table::pack_tables::interface::PackTablesServicePort as _;
use ryo_table::table::schema::{ColumnNumber, Shape};
use ryo_table::table::types::{
    CellKind, CellWord, ColumnName, Count, PackedColumn, RowCount, ShapeColumn,
};
use ryo_table::table_write::interface::TableWriteServicePort as _;
use ryo_table::tables::interface::TablesServicePort as _;
use ryo_table::tables::types::WorkerShare;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as _;
use ryo_tree::trees::interface::TreesServicePort as _;
use std::iter::Empty;
use std::path::Path;
use std::sync::{Arc, Mutex, RwLock};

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

struct NoRun<Prefix>(Prefix);
impl<Prefix: PrefixServicePort> Run<TestStore> for NoRun<Prefix> {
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

struct ConstBudget(Result<ToolMessage>);
impl RuleBudgetServicePort for ConstBudget {
    fn check(&self, _: RuleOrdinal) -> Result<ToolMessage> {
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
            runner: NoRun(ryo_operators::factory::new(Off, trees.lookup().clone()).prefix()),
            operators: Arc::new(crate::scan::service_test::test_catalog()),
            classifier: crate::completeness::factory::new(Off),
        },
        trees.locate(),
        ConstBudget(Ok(BudgetCheck::Fits)),
        Off,
        crate::cross_file::service_test::dictionaries(Off),
        trees,
    );
    let mut buffers = FileBuffers::from(factory.worker(WorkerShare(Count::from(1_usize))));
    let shape = Shape::from(vec![ShapeColumn {
        name: ColumnName::from("file".to_owned()),
        kind: CellKind::File,
    }]);
    let mut logical = ryo_operators::prepare::service::logical_program();
    let src = PlanInput::Supplied(InputNumber::from(0_usize));
    ryo_operators::prepare::service::input(&mut logical, src, shape);
    let call = OperatorCall::Project(ProjectArguments {
        from: 0_usize.into(),
        columns: vec![ColumnName::from("file".to_owned())],
    });
    let inputs = [src];
    let _id = ryo_operators::prepare::service::node(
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
    let answer_words = AnswerWords::new();
    let empty_path_ids = FxHashMap::default();
    let shard_paths = ShardPaths::borrowing(&[], &empty_path_ids);
    let req = PublishRequest::<TestStore> {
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
        file_sources: &file_sources,
        words: &words,
        answer_words: &answer_words,
    };
    let mut locate_cache = LocateCache::new(
        crate::scan::service_test::fake_store::trees(Off).locate(),
        Off,
    );
    let mut memo = EvaluatedMemo::<TestStore>::default();
    let obs = StubObs(ProjectSearchScope::default());
    let answer = svc
        .publish_emit_answer(&mut buffers, &req, &obs, &mut locate_cache, &mut memo)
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
    let progs = ryo_programs::programs(
        FrozenDictionary::default(),
        TextId::from(0_u32),
        Vec::new(),
        Vec::new(),
    );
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
            observe: &obs,
        },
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
    let joined = JoinedHandovers::<TestStore> {
        words: crate::cross_file::service_test::dictionaries(Off)
            .layer(&FrozenDictionary::default()),
        paths: Vec::new(),
        path_ids: FxHashMap::default(),
        blocks: RwLock::new(FxHashMap::default()),
        frontiers: RwLock::new(FxHashMap::default()),
        dispatched_requests: Vec::new(),
        notes: FxHashMap::default(),
        manifests: FxHashMap::default(),
    };
    let shared = FrozenDictionary::default();
    let tracker = ReaderTracker::default();
    let groups = vec![vec![single_work_entry(0_usize, 0_u32, 0_u32)]];
    let stores = Arc::new(Store::default());
    let data = ShardData {
        run: &run,
        joined: &joined,
        shared_words: &shared,
        active_populations: &[],
        tracker: &tracker,
        groups: &groups,
    };

    // Budget Exceeds -> RuleAnswer::Refused(FileRefusal::OverBudget)
    let trees = crate::scan::service_test::fake_store::trees(Off);
    let svc_exceeds = super::factory::new(
        services(Arc::clone(&stores)),
        CompletenessParts {
            runner: NoRun(ryo_operators::factory::new(Off, trees.lookup().clone()).prefix()),
            operators: Arc::new(crate::scan::service_test::test_catalog()),
            classifier: crate::completeness::factory::new(Off),
        },
        trees.locate(),
        ConstBudget(Ok(BudgetCheck::Exceeds)),
        Off,
        crate::cross_file::service_test::dictionaries(Off),
        trees.clone(),
    );
    check(&svc_exceeds, &data, ExpectedFailure::OverBudget);
    // Budget Err -> CrossFileError::MemoryRead(original message)
    let svc_err = super::factory::new(
        services(stores),
        CompletenessParts {
            runner: NoRun(ryo_operators::factory::new(Off, trees.lookup().clone()).prefix()),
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
        ExpectedFailure::Unreadable(ToolMessage::from("procfs unreadable".to_owned())),
    );
}

enum ExpectedFailure {
    OverBudget,
    Unreadable(ToolMessage),
}
fn check<L>(
    service: &impl EvaluateServicePort<Store, L, Off>,
    data: &ShardData<'_, TestStore, NoHost, StubObs>,
    budget: ExpectedFailure,
) {
    match budget {
        ExpectedFailure::OverBudget => {
            let ans = Vec::from(
                service
                    .run_shard(data, ShardOrdinal::from(0_u32), ShardCount::from(1_u32))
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
                service
                    .run_shard(data, ShardOrdinal::from(0_u32), ShardCount::from(1_u32))
                    .err(),
                Some(CrossFileError::MemoryRead(message))
            );
        }
    }
}

struct ObserveReleaseBudget<'a> {
    joined: &'a JoinedHandovers<TestStore>,
    snapshots: Arc<Mutex<Vec<(RuleOrdinal, Count, Count)>>>,
}

impl RuleBudgetServicePort for ObserveReleaseBudget<'_> {
    fn check(&self, rule: RuleOrdinal) -> Result<ToolMessage> {
        let mut guard = self.snapshots.lock().expect("lock snapshots");
        guard.push((
            rule,
            self.joined.live_block_count(),
            self.joined.live_frontier_count(),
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
        blocks: RwLock::new(FxHashMap::default()),
        frontiers: RwLock::new(FxHashMap::default()),
        dispatched_requests: Vec::new(),
        notes: FxHashMap::default(),
        manifests: FxHashMap::default(),
    };
    let file0 = FileId::from(0_u32);
    let blk0 = CarriedBlock::from(0_u32);
    joined.insert_block(
        BlockKey {
            file: file0,
            block: blk0,
        },
        packed,
    );
    joined.insert_frontier(
        FrontierSlotKey {
            file: file0,
            binding: BindingPlace(Count::from(0_usize)),
            request: RequestPlace::from(0_u32),
        },
        OwnedCutFrontier::Rows {
            inputs: Box::from([CarriedInput::Block(blk0)]),
            partial: Box::new([]),
        },
    );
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
    let joined = build_one_block_joined(&stores);
    let inv = [FilePath::from("a.txt".to_owned())];
    let tracker = build_release_tracker(&inv, &joined);
    assert_eq!(joined.live_block_count(), Count::from(1_usize));
    assert_eq!(joined.live_frontier_count(), Count::from(1_usize));

    let progs = ryo_programs::programs(
        FrozenDictionary::default(),
        TextId::from(0_u32),
        Vec::new(),
        Vec::new(),
    );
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
            observe: &obs,
        },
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
        joined: &joined,
        snapshots: Arc::clone(&snapshots),
    };
    let trees = crate::scan::service_test::fake_store::trees(Off);
    let svc = super::factory::new(
        services(stores),
        CompletenessParts {
            runner: NoRun(ryo_operators::factory::new(Off, trees.lookup().clone()).prefix()),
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
        tracker: &tracker,
        groups: &groups,
    };
    let answers = Vec::from(
        svc.run_shard(&data, ShardOrdinal::from(0_u32), ShardCount::from(1_u32))
            .expect("shard succeeds"),
    );
    assert_eq!(answers.len(), 2_usize);

    let snaps = snapshots.lock().expect("lock snapshots");
    let expected = [
        (
            RuleOrdinal::from(0_u32),
            Count::from(1_usize),
            Count::from(1_usize),
        ),
        (
            RuleOrdinal::from(1_u32),
            Count::from(0_usize),
            Count::from(0_usize),
        ),
    ];
    assert_eq!(snaps.as_slice(), &expected);
    assert_eq!(tracker.live_block_count(), Count::from(0_usize));
}

fn services(
    stores: Arc<Store>,
) -> EvaluationServices<
    Store,
    impl FramingServicePort<Off>,
    impl LastReaderServicePort,
    impl ReadinessServicePort,
    impl RepeatsServicePort,
> {
    let catalog = Arc::new(CatalogService);
    let dictionaries = crate::cross_file::service_test::dictionaries(Off);
    let operators = Arc::new(crate::scan::service_test::test_catalog());
    let framing = framing::factory::new(
        Arc::clone(&catalog),
        joined::factory::new(Arc::clone(&catalog), dictionaries.clone(), Off),
        readiness::factory::new(Arc::clone(&catalog), Arc::clone(&operators)),
        last_reader::factory::new(Off),
        dictionaries,
        Off,
    );
    EvaluationServices {
        stores,
        framing,
        last_reader: last_reader::factory::new(Off),
        readiness: readiness::factory::new(Arc::clone(&catalog), operators),
        repeats: repeats::factory::new(catalog, Off),
    }
}
