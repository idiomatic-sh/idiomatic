//! Unit tests for `run_shard` budget check (`OverBudget` vs `MemoryRead`) and empty group handling.

use super::service::run_shard;
use crate::cross_file::concepts::budget::interface::RuleBudget;
use crate::cross_file::concepts::framing::types::{RequestIndex, ShardContext, WorkEntry};
use crate::cross_file::concepts::joined::types::JoinedHandovers;
use crate::cross_file::concepts::last_reader::types::{RepeatEligibility, WorkScope};
use crate::cross_file::concepts::population::types::ClosedPopulations;
use crate::cross_file::errors::CrossFileError;
use crate::cross_file::types::{
    BudgetCheck, CrossFileRequest, CrossFileRun, ProjectAuthority, ProjectInputs, ProjectRoot,
    ShardCount, ShardOrdinal,
};
use crate::scan::concepts::answers::types::RowKeeping;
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
use ryo_relations::CatalogService;
use ryo_store::{ColumnPoolService, Store, Stores};
use ryo_symbols::{Dictionary, FrozenDictionary, TextId};
use ryo_table::{Count, Shape, TableFill};
use ryo_tree::LocateService;
use std::path::Path;

type TestStore = Store<ColumnPoolService<Off>, Off>;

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
        _: &[ryo_table::CellWord],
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

fn single_work_entry() -> WorkEntry {
    WorkEntry {
        order: Count::from(0_usize),
        request_index: RequestIndex(0_usize),
        request: RequestPlace::from(0_u32),
        binding: BindingPlace(Count::from(0_usize)),
        rule: RuleOrdinal::from(0_u32),
        rows: RowKeeping::EveryRow,
        scope: WorkScope {
            binding: BindingPlace(Count::from(0_usize)),
            inventory: Count::from(0_usize),
            files: Count::from(0_usize),
        },
        repeat: RepeatEligibility::Single,
        project_key: None,
    }
}

#[test]
fn run_shard_handles_over_budget_and_memory_read_error() {
    let progs = ryo_programs::load::service::programs(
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
        blocks: FxHashMap::default(),
        frontiers: FxHashMap::default(),
        notes: FxHashMap::default(),
        manifests: FxHashMap::default(),
    };
    let shared = FrozenDictionary::default();
    let retained = ClosedPopulations::new();
    let groups = vec![vec![single_work_entry()]];
    let stores = Stores::new(ColumnPoolService::new(Off), Off);
    let locate = LocateService::new(Off);

    // Budget Exceeds -> RuleAnswer::Refused(FileRefusal::OverBudget)
    let exceeds = ConstBudget(Ok(BudgetCheck::Exceeds));
    let ctx_exceeds = ShardContext {
        run: &run,
        joined: &joined,
        shared_words: &shared,
        retained: &retained,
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
