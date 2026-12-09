//! Unit tests for `run_shard` budget check (`OverBudget` vs `MemoryRead`) and empty group handling.

use super::service::run_shard;
use crate::cross_file::concepts::budget::interface::RuleBudget;
use crate::cross_file::concepts::framing::types::{RequestIndex, ShardContext, WorkEntry};
use crate::cross_file::concepts::joined::types::{
    BlockKey, FrontierSlotKey, JoinedHandovers, OwnedCutFrontier,
};
use crate::cross_file::concepts::last_reader::service::{ReaderItem, count_readers};
use crate::cross_file::concepts::last_reader::types::{
    ReaderTracker, RepeatEligibility, WorkScope,
};
use crate::cross_file::concepts::population::types::{ClosedPopulations, ProjectPopulationSlot};
use crate::cross_file::errors::CrossFileError;
use crate::cross_file::service_test::fake_store::{FakeStore, FakeStores};
use crate::cross_file::types::{
    BudgetCheck, CrossFileRequest, CrossFileRun, ProjectAuthority, ProjectInputs, ProjectRoot,
    ShardCount, ShardOrdinal,
};
use crate::scan::concepts::answers::types::RowKeeping;
use crate::scan::concepts::crossing_origins::types::{CarriedBlock, CarriedInput};
use crate::scan::concepts::file_relations::interface::HostTables;
use crate::scan::concepts::outcomes::types::{BindingPlace, RuleAnswer};
use crate::scan::errors::FileRefusal;
use crate::scan::types::RequestPlace;
use instrumentation::Off;
use rustc_hash::FxHashMap;
use ryo_language::{
    FilePath, FileProject, GivenProjectInventory, ObservedEntries, ObservedEntryState,
    ProjectSearchScope, RootPath, ToolMessage,
};
use ryo_operators::{
    FileBuffers, HostedNumber, OperatorFault, PlanInputs, PlanNodeId, PreparedProgram, Resources,
    RuleOrdinal, Run,
};
use ryo_relations::{CatalogService, FileId};
use ryo_symbols::{Dictionary, FrozenDictionary, TextId};
use ryo_table::{
    CellKind, CellWord, ColumnName, Count, PackTables as _, PackedColumn, RowCount, Shape,
    ShapeColumn, StoreFactory as _, TableFill, TableWrite as _, Tables as _, WorkerShare,
};
use ryo_tree::LocateService;
use std::path::Path;
use std::sync::{Mutex, RwLock};

type TestStore = FakeStore;

struct NoHost;
impl HostTables for NoHost {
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

struct NoRun;
impl Run<TestStore> for NoRun {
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

struct ConstBudget(Result<BudgetCheck, ToolMessage>);
impl RuleBudget for ConstBudget {
    fn check(&self, _: RuleOrdinal) -> Result<BudgetCheck, ToolMessage> {
        self.0.clone()
    }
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
    let reqs = [CrossFileRequest::<NoHost> {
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
        words: ryo_symbols::intern::service::layer(&FrozenDictionary::default()),
        paths: Vec::new(),
        path_ids: FxHashMap::default(),
        blocks: RwLock::new(FxHashMap::default()),
        frontiers: RwLock::new(FxHashMap::default()),
        notes: FxHashMap::default(),
        manifests: FxHashMap::default(),
    };
    let shared = FrozenDictionary::default();
    let retained = ClosedPopulations::new();
    let tracker = ReaderTracker::default();
    let groups = vec![vec![single_work_entry(0_usize, 0_u32, 0_u32)]];
    let stores = FakeStores::default();
    let locate = LocateService::new(Off);

    // Budget Exceeds -> RuleAnswer::Refused(FileRefusal::OverBudget)
    let exceeds = ConstBudget(Ok(BudgetCheck::Exceeds));
    let ctx_exceeds = ShardContext {
        run: &run,
        joined: &joined,
        shared_words: &shared,
        retained: &retained,
        tracker: &tracker,
        groups: &groups,
        catalog: &CatalogService,
        runner: &NoRun,
        locate: &locate,
        budget: &exceeds,
        instruments: &Off,
    };
    let ans = run_shard(
        &stores,
        &ctx_exceeds,
        ShardOrdinal::from(0_u32),
        ShardCount::from(1_u32),
    )
    .expect("exceeds is rule refusal")
    .into_ordered();
    assert_eq!(ans.len(), 1_usize);
    assert!(matches!(
        ans[0].answer,
        RuleAnswer::Refused(FileRefusal::OverBudget)
    ));

    // Budget Err -> CrossFileError::MemoryRead(original message)
    let read_err = ConstBudget(Err(ToolMessage::from("procfs unreadable".to_owned())));
    let ctx_err = ShardContext {
        budget: &read_err,
        ..ctx_exceeds
    };
    let err = run_shard(
        &stores,
        &ctx_err,
        ShardOrdinal::from(0_u32),
        ShardCount::from(1_u32),
    )
    .err();
    assert_eq!(
        err,
        Some(CrossFileError::MemoryRead(ToolMessage::from(
            "procfs unreadable".to_owned()
        )))
    );
}

struct ObserveReleaseBudget<'a> {
    joined: &'a JoinedHandovers<TestStore>,
    snapshots: Mutex<Vec<(RuleOrdinal, Count, Count)>>,
}

impl RuleBudget for ObserveReleaseBudget<'_> {
    fn check(&self, rule: RuleOrdinal) -> Result<BudgetCheck, ToolMessage> {
        let mut guard = self.snapshots.lock().expect("lock snapshots");
        guard.push((
            rule,
            self.joined.live_block_count(),
            self.joined.live_frontier_count(),
        ));
        Ok(BudgetCheck::Exceeds)
    }
}

fn build_one_block_joined(stores: &FakeStores) -> JoinedHandovers<TestStore> {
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
        words: ryo_symbols::intern::service::layer(&FrozenDictionary::default()),
        paths: Vec::new(),
        path_ids: FxHashMap::default(),
        blocks: RwLock::new(FxHashMap::default()),
        frontiers: RwLock::new(FxHashMap::default()),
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
    count_readers(&items, joined, &Off)
}

#[test]
fn run_shard_releases_carried_tables_and_frontiers_before_run_ends() {
    let stores = FakeStores::default();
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
    let reqs = [CrossFileRequest::<NoHost> {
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
    let retained = ClosedPopulations::new();
    let groups = vec![vec![
        single_work_entry(0_usize, 0_u32, 0_u32),
        single_work_entry(1_usize, 1_u32, 1_u32),
    ]];
    let locate = LocateService::new(Off);
    let budget = ObserveReleaseBudget {
        joined: &joined,
        snapshots: Mutex::new(Vec::new()),
    };
    let ctx = ShardContext {
        run: &run,
        joined: &joined,
        shared_words: &shared,
        retained: &retained,
        tracker: &tracker,
        groups: &groups,
        catalog: &CatalogService,
        runner: &NoRun,
        locate: &locate,
        budget: &budget,
        instruments: &Off,
    };
    let answers = run_shard(
        &stores,
        &ctx,
        ShardOrdinal::from(0_u32),
        ShardCount::from(1_u32),
    )
    .expect("shard succeeds")
    .into_ordered();
    assert_eq!(answers.len(), 2_usize);

    let snaps = budget.snapshots.lock().expect("lock snapshots");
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
