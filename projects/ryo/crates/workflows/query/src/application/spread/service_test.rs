//! Behavioral proofs for the scheduler-backed spread.
use super::interface::SpreadServicePort;
use super::types::ShardCap;
use crate::cases_test::language::EmptyLanguage;
use crate::cases_test::tables::{Store as MinimalStore, TestTable};
use crate::cases_test::{catalog, engine, plan};
use crate::outbound::path_globs::types::SortedPaths;
use crate::outbound::scheduler::adapters::rayon_over::factory as rayon_scheduler;
use crate::outbound::scheduler::fixtures::fake::{FailingSchedulerFake, SchedulerFake};
use crate::outbound::scheduler::interface::SchedulerOutboundPort;
use crate::outbound::scheduler::types::{SelectedScheduler, WorkerCount, WorkersAsked};
use core::iter::Empty;
use instrumentation::Off;
use instrumentation::recording::Recorder;
use ryo_engine::answers::types::{AbsentWord, RowKeeping};
use ryo_engine::cross_file::errors::CrossFileError;
use ryo_engine::cross_file::interface::{CrossFileServicePort, CrossFileSessionServicePort as _};
use ryo_engine::cross_file::types::{
    ClosedPopulations, ClosedRule, CrossFileAnswers, CrossFileRequest, CrossFileRun, Handovers,
    ProjectAuthority, ProjectInputs, ProjectRoot, RequestFile, ShardCount,
};
use ryo_engine::host_tables::interface::HostTablesServicePort;
use ryo_engine::host_tables::types::HostValue;
use ryo_engine::missing::interface::MissingServicePort as MissingContribution;
use ryo_engine::rule_budget::interface::RuleBudgetServicePort;
use ryo_engine::rule_budget::types::BudgetCheck;
use ryo_engine::scan::errors::FileRefusal;
use ryo_engine::scan::types::{
    BindingLayout, BindingPlace, FileBytes, RequestPlace, RuleAnswer, ScanBinding,
};
use ryo_engine::shard_spread::interface::ShardSpreadServicePort;
use ryo_engine::source_read::interface::SourceReadServicePort as CrossFileSource;
use ryo_engine::source_read::types::ProjectSource;
use ryo_language::author::types::{
    FilePath, GivenProjectInventory, ObservedEntries, ObservedEntryState, ProjectSearchScope,
    RootPath, SourcePath, ToolMessage,
};
use ryo_language::connection::concepts::file_project::interface::FileProjectServicePort as FileProject;
use ryo_operators::operator_catalog::types::OperatorCall;
use ryo_operators::prepare::interface::PrepareServicePort as _;
use ryo_operators::prepare::types::{HostedNumber, PreparedProgram, RuleOrdinal, StepScope};
use ryo_operators::steps::types::{PlanNodeId, RelationInput, StepNumber};
use ryo_plan::expansion::types::{EmitSubject, PlanEmit, PlanRelation, RelationSource, RuleEmit};
use ryo_plan::lower::interface::LowerServicePort as _;
use ryo_plan::lower::types::LogicalInputs;
use ryo_plan::lower::types::{BindingNumber, BindingSlice, Plan, PlannedRule, WorkerRule};
use ryo_plan::partition::types::{RuleCut, RuleSlice};
use ryo_programs::load::types::{
    Admission, AdmittedRule, HostFiles, HostSlicing, InventoryNeed, LayoutUse, LoadEntry,
    ProgramAbsentWordView, ProgramBase, ProgramParts, ProgramSymbolsView, Programs, RuleCoverage,
};
use ryo_relations::catalog::interface::CatalogServicePort as _;
use ryo_relations::catalog::types::Relation;
use ryo_relations::cells::types::FileId;
use ryo_relations::description::types::RelationName;
use ryo_symbols::intern::interface::InternServicePort as _;
use ryo_symbols::lookup::types::{FrozenDictionary, TextBytes};
use ryo_table::table::schema::{ColumnNumber, Shape};
use ryo_table::table::types::{ColumnName, Count, ShapeColumn};
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

/// Empty host tables double for cross-file spread tests without hosted relations.
#[derive(Debug, Default)]
struct EmptyHosts;

impl HostTablesServicePort for EmptyHosts {
    fn shapes(&self) -> &[Shape] {
        &[]
    }

    fn columns(
        &self,
        _relation: HostedNumber,
    ) -> Result<impl Iterator<Item = impl ExactSizeIterator<Item = HostValue<'_>>>, FileRefusal>
    {
        Ok(core::iter::empty::<Empty<HostValue<'_>>>())
    }
}

/// Empty missing-contribution adapter for tests.
#[derive(Debug, Default)]
struct EmptyMissing;

impl MissingContribution for EmptyMissing {
    fn missing_contribution(&self, _root: &RootPath, _path: &FilePath) -> ToolMessage {
        ToolMessage::from("missing".to_owned())
    }
}

/// Empty file-project bridge for tests.
#[derive(Debug, Default)]
struct EmptyProject {
    /// Declared search scope.
    scope: ProjectSearchScope,
}

impl FileProject for EmptyProject {
    fn entry(&self, _path: &Path) -> ObservedEntryState {
        ObservedEntryState::Missing
    }
    fn entries(&self, _paths: &[FilePath]) -> ObservedEntries {
        ObservedEntries::default()
    }
    fn search_scope(&self) -> &ProjectSearchScope {
        &self.scope
    }
}

impl CrossFileSource for EmptyProject {
    fn read_bytes(&self, _path: SourcePath<'_>) -> ProjectSource {
        ProjectSource::Unavailable
    }
}

/// Budget guard that fails once the call threshold is reached to test per-shard error propagation.
#[derive(Debug)]
struct FailOnNthRuleBudget {
    /// Call counter.
    calls: AtomicUsize,
    /// Fail when `calls >= fail_at`.
    fail_at: usize,
}

impl FailOnNthRuleBudget {
    /// Creates a budget failing on call `fail_at` (0-indexed).
    const fn new(fail_at: usize) -> Self {
        Self {
            calls: AtomicUsize::new(0_usize),
            fail_at,
        }
    }
}

impl RuleBudgetServicePort for FailOnNthRuleBudget {
    fn check(&self) -> Result<BudgetCheck, ToolMessage> {
        let seen = self.calls.fetch_add(1_usize, Ordering::SeqCst);
        if seen >= self.fail_at {
            return Err(ToolMessage::from("shard budget probe failed".to_owned()));
        }
        Ok(BudgetCheck::Fits)
    }
}

/// Exercise the selected spread and budget through the engine's production entry.
fn build_service_with_budget<S, B>(
    spread: S,
    budget: B,
) -> impl CrossFileServicePort<Store = MinimalStore, Instruments = Off>
where
    S: ShardSpreadServicePort<MinimalStore> + 'static,
    B: RuleBudgetServicePort + 'static,
{
    engine::cross_file(
        Arc::new(MinimalStore),
        Arc::new(EmptyLanguage(Off)),
        EmptyMissing,
        budget,
        spread,
        Off,
    )
}

/// Builds a `CrossFileService` with an unbounded budget.
fn build_service<S>(
    scheduler: S,
    recorder: Recorder,
) -> impl CrossFileServicePort<Store = MinimalStore, Instruments = Off>
where
    S: SchedulerOutboundPort + 'static,
{
    build_service_with_budget(
        super::factory::new(
            SelectedScheduler::<Arc<S>, Arc<S>>::Sequential(Arc::new(scheduler)),
            ShardCap::Unlimited,
            recorder,
        ),
        engine::budget(Off),
    )
}

/// Resolve the relation through the same catalog used to shape the prepared base.
fn file_package_name() -> RelationName {
    let cat = catalog::catalog(Off);
    RelationName::from(<&str>::from(cat.name(Relation::FilePackage)).to_owned())
}

/// Builds one admitted cross-file [`LoadEntry`] for `rule` from `prepared`.
fn make_cross_file_entry(rule: RuleOrdinal, prepared: PreparedProgram) -> LoadEntry {
    LoadEntry {
        rule,
        result: Ok(AdmittedRule {
            plan: prepared,
            bases: Box::from([ProgramBase {
                name: file_package_name(),
                input: RelationInput::from(0_u32),
                node: PlanNodeId::from(0_u32),
            }]),
            hosted: Box::new([]),
            admission: Admission {
                file_cells: HostFiles::Unkeyed,
                sliced_host: HostSlicing::Unsliced,
                file_inventory: InventoryNeed::Unneeded,
                layout: LayoutUse::Unproved,
            },
            coverage: vec![(
                BindingSlice::Ordinary,
                RuleCoverage {
                    emit: StepScope::CrossFile,
                    frontiers: Box::new([]),
                    reads: Box::from([file_package_name()]),
                    negative_file: Box::new([]),
                    negative_project: Box::new([]),
                },
            )],
        }),
    }
}

/// Builds a two-rule project-only `Programs` so `CrossFileService` constructs >= 2 work groups.
fn build_two_group_programs() -> Programs {
    let rec = Recorder::default();
    let lower = plan::lower(rec.clone());
    let dict_service = catalog::dictionaries(Off);
    let prepare = plan::prepare(catalog::dictionaries(rec.clone()), rec);
    let cat = catalog::catalog(Off);

    let mut dict = dict_service.layer(&FrozenDictionary::default());
    let _empty = dict_service.intern(&mut dict, TextBytes::from(&[][..]));
    let absent = dict_service.reserve(&mut dict, TextBytes::from(&[][..]));
    let cols: Vec<ShapeColumn> = cat
        .columns(Relation::FilePackage)
        .iter()
        .map(|&column| ShapeColumn {
            name: ColumnName::from(<&str>::from(cat.column_name(column)).to_owned()),
            kind: cat.kind(column),
        })
        .collect();
    let relations = vec![PlanRelation {
        name: file_package_name(),
        source: RelationSource::Catalog(Relation::FilePackage),
        shape: Shape::from(cols),
    }];

    let make_rule = |ord: u32| PlannedRule {
        rule: RuleOrdinal::from(ord),
        steps: vec![OperatorCall::Base(RelationInput::from(0_u32))],
        emit: RuleEmit::Written(PlanEmit {
            step: StepNumber::from(0_usize),
            subject: EmitSubject::from("path".to_owned()),
            key: vec![ColumnName::from("path".to_owned())],
            subject_column: ColumnNumber::from(0_u32),
        }),
        cut: RuleCut::ProjectOnly,
        slice: RuleSlice::Unsliced,
        scopes: vec![StepScope::CrossFile],
    };

    let rules = vec![make_rule(0_u32), make_rule(1_u32)];
    let plan_obj = Plan {
        indices: [
            (RuleOrdinal::from(0_u32), Count::from(0_usize)),
            (RuleOrdinal::from(1_u32), Count::from(1_usize)),
        ]
        .into_iter()
        .collect(),
        relations,
        rules: rules.clone(),
        unplanned: Vec::new(),
    };

    let entries = rules
        .iter()
        .enumerate()
        .map(|(idx, planned)| {
            let worker = [WorkerRule {
                rule: planned.rule,
                binding: BindingNumber(Count::from(idx)),
                slice: BindingSlice::Ordinary,
                given: Vec::new(),
            }];
            let graph = lower.logical(&plan_obj, &worker);
            let inputs = LogicalInputs::from(&graph);
            let logical = lower.program(&inputs);
            let prepared = prepare
                .prepare(&logical, &[], &mut dict)
                .expect("prepare project-only rule");
            make_cross_file_entry(planned.rule, prepared)
        })
        .collect();
    let frozen = dict_service.freeze(dict);
    Programs::from(ProgramParts {
        symbols: frozen,
        absent,
        catalogs: vec![plan_obj],
        rules: entries,
    })
}

/// A completed scheduler invocation can still contain per-rule refusals.
fn assert_complete_spread(answers: &CrossFileAnswers<TestTable>) {
    assert!(answers.unread.is_empty());
    assert_eq!(answers.dependencies.len(), answers.rules.len());
    for (dep, rule) in answers.dependencies.iter().zip(&answers.rules) {
        assert_eq!(dep.request, rule.request);
        assert!(dep.consulted.is_empty() && dep.observed.is_empty());
    }
    for result in &answers.rules {
        assert!(
            matches!(&result.answer, RuleAnswer::Empty { partial } if partial.is_empty())
                && result.skipped.is_empty()
                && result.partial.is_empty(),
            "a completed shard must deliver the expected complete answer, got {result:?}",
        );
    }
}

/// Runs a non-empty two-group cross-file batch through `service`.
fn run_two_groups<C>(
    service: &C,
    loaded: &Programs,
) -> Result<CrossFileAnswers<TestTable>, CrossFileError>
where
    C: CrossFileServicePort<Store = MinimalStore, Instruments = Off>,
{
    let root = RootPath::from("/repo".to_owned());
    let scope = ProjectSearchScope::Undeclared;
    let given = GivenProjectInventory::default();
    let observe = EmptyProject::default();
    let paths = SortedPaths::from(vec![
        FilePath::from("src/beta.txt".to_owned()),
        FilePath::from("src/alpha.txt".to_owned()),
    ]);
    let inv = paths.as_ref();
    let inv_files: Vec<RequestFile<'_>> = inv
        .iter()
        .enumerate()
        .map(|(idx, path)| RequestFile::Read {
            file: FileId::from(u32::try_from(idx).unwrap_or(u32::MAX)),
            path: SourcePath::from(path.as_ref()),
            bytes: FileBytes::from(&b"hello"[..]),
        })
        .collect();
    let bindings = [
        ScanBinding {
            load: Count::from(0_usize),
            rule: RuleOrdinal::from(0_u32),
            slice: BindingSlice::Ordinary,
            hosted: Box::new([]),
            layout: BindingLayout::NoneNeeded,
            given: Box::new([]),
        },
        ScanBinding {
            load: Count::from(0_usize),
            rule: RuleOrdinal::from(1_u32),
            slice: BindingSlice::Ordinary,
            hosted: Box::new([]),
            layout: BindingLayout::NoneNeeded,
            given: Box::new([]),
        },
    ];
    let closed_rules_a = [ClosedRule {
        binding: BindingPlace(Count::from(0_usize)),
        rule: RuleOrdinal::from(0_u32),
        rows: RowKeeping::EveryRow,
    }];
    let closed_rules_b = [ClosedRule {
        binding: BindingPlace(Count::from(1_usize)),
        rule: RuleOrdinal::from(1_u32),
        rows: RowKeeping::EveryRow,
    }];
    let requests = [
        CrossFileRequest::<EmptyHosts, EmptyProject> {
            programs: loaded,
            request: RequestPlace::from(0_u32),
            inputs: ProjectInputs {
                root: &root,
                authority: ProjectAuthority::Given,
                root_check: ProjectRoot::Usable,
                inventory: inv,
                scope: &scope,
                given_inventory: &given,
            },
            observe: &observe,
            rules: &closed_rules_a,
            inventory_files: &inv_files,
            files: &inv_files,
            hosted: &[],
        },
        CrossFileRequest::<EmptyHosts, EmptyProject> {
            programs: loaded,
            request: RequestPlace::from(1_u32),
            inputs: ProjectInputs {
                root: &root,
                authority: ProjectAuthority::Given,
                root_check: ProjectRoot::Usable,
                inventory: inv,
                scope: &scope,
                given_inventory: &given,
            },
            observe: &observe,
            rules: &closed_rules_b,
            inventory_files: &inv_files,
            files: &inv_files,
            hosted: &[],
        },
    ];
    let mut handover = service.handover(
        ProgramSymbolsView::from(loaded).0,
        AbsentWord::Known(ProgramAbsentWordView::from(loaded).0),
        &[],
    );
    service.receive(&mut handover);
    let mut retained = ClosedPopulations::default();
    C::Session::from((
        service,
        CrossFileRun {
            requests: &requests,
            bindings: &bindings,
            registered_work: Count::from(requests.len()),
        },
    ))
    .cross_file(Handovers(vec![handover]), &mut retained)
}

#[test]
fn empty_cross_file_run_completes_cleanly_and_records_points() {
    let recorder = Recorder::default();
    let service = build_service(
        SchedulerFake::with_workers(WorkerCount::from(2_u32)),
        recorder.clone(),
    );
    let mut retained = ClosedPopulations::default();
    let run = CrossFileRun::<EmptyHosts, EmptyProject> {
        requests: &[],
        bindings: &[],
        registered_work: Count::from(0_usize),
    };
    let answer =
        run_empty(&service, run, &mut retained).expect("empty cross-file run must succeed");
    assert!(answer.rules.is_empty(), "empty run produces no answers");
    let snapshot = recorder
        .snapshot()
        .expect("cross-file spread must record balanced instrumentation spans");
    let empty = snapshot
        .threads
        .values()
        .filter_map(|thread| thread.points.get("query.spread.cross_file"))
        .filter_map(|point| point.outcomes.get("empty"))
        .sum::<u64>();
    assert_eq!(empty, 1_u64, "empty batches emit one spread outcome");

    let failing_service = build_service(FailingSchedulerFake::unavailable(), Recorder::default());
    let run_two = CrossFileRun::<EmptyHosts, EmptyProject> {
        requests: &[],
        bindings: &[],
        registered_work: Count::from(0_usize),
    };
    let empty_fail = run_empty(&failing_service, run_two, &mut retained)
        .expect("zero-group cross-file run completes without invoking scheduler");
    assert!(
        empty_fail.rules.is_empty(),
        "zero-group run produces no answers"
    );
}

/// Runs an empty cross-file session through `service`.
fn run_empty<C>(
    service: &C,
    run: CrossFileRun<'_, EmptyHosts, EmptyProject>,
    retained: &mut ClosedPopulations<TestTable>,
) -> Result<CrossFileAnswers<TestTable>, CrossFileError>
where
    C: CrossFileServicePort<Store = MinimalStore, Instruments = Off>,
{
    C::Session::from((service, run)).cross_file(Handovers(Vec::new()), retained)
}

#[test]
fn two_groups_keep_request_order_with_rayon_and_serial_schedulers() {
    let loaded = build_two_group_programs();

    let rayon_rec = Recorder::default();
    let scheduler_rec = Recorder::default();
    let rayon_sched = rayon_scheduler::new(WorkersAsked::from(4_u32), scheduler_rec.clone());
    let rayon_svc = build_service(rayon_sched, rayon_rec.clone());
    let rayon_ans = run_two_groups(&rayon_svc, &loaded).expect("rayon two-group spread succeeds");
    assert_eq!(
        rayon_ans.rules.len(),
        2_usize,
        "two closed rules must produce two answers"
    );
    let rayon_order: Vec<(u32, u32)> = rayon_ans
        .rules
        .iter()
        .map(|entry| (u32::from(entry.request), u32::from(entry.rule)))
        .collect();

    let serial_rec = Recorder::default();
    let serial_svc = build_service(
        SchedulerFake::with_workers(WorkerCount::from(1_u32)),
        serial_rec.clone(),
    );
    let serial_ans =
        run_two_groups(&serial_svc, &loaded).expect("serial two-group spread succeeds");
    for answers in [&rayon_ans, &serial_ans] {
        assert_eq!(answers.rules.len(), 2_usize);
        assert_complete_spread(answers);
    }
    let serial_order: Vec<(u32, u32)> = serial_ans
        .rules
        .iter()
        .map(|entry| (u32::from(entry.request), u32::from(entry.rule)))
        .collect();
    let expected = [(0_u32, 0_u32), (1_u32, 1_u32)];
    assert_eq!(rayon_order, expected);
    assert_eq!(serial_order, expected);

    let scheduler = scheduler_rec.snapshot().expect("balanced scheduler spans");
    let jobs_in = scheduler
        .threads
        .values()
        .filter_map(|thread| thread.points.get("scheduler.spread"))
        .filter_map(|point| point.counts.get("jobs_in"))
        .sum::<u64>();
    assert_eq!(jobs_in, 2_u64, "the chosen pool receives both shards");

    let snap = rayon_rec.snapshot().expect("balanced rayon spread spans");
    let completed = snap
        .threads
        .values()
        .filter_map(|thread_snap| thread_snap.points.get("query.spread.cross_file"))
        .filter_map(|point_snap| point_snap.outcomes.get("completed"))
        .sum::<u64>();
    assert_eq!(
        completed, 1_u64,
        "non-empty spread must record query.spread.cross_file completed=1 (not empty)"
    );
}

#[test]
fn scheduler_failure_reports_workers_failed() {
    let loaded = build_two_group_programs();
    let fail_sched_rec = Recorder::default();
    let fail_sched_svc = build_service(FailingSchedulerFake::unavailable(), fail_sched_rec.clone());
    let sched_err = run_two_groups(&fail_sched_svc, &loaded)
        .expect_err("failing scheduler must abort non-empty cross-file spread");
    assert!(
        matches!(sched_err, CrossFileError::WorkersFailed),
        "scheduler error must map to CrossFileError::WorkersFailed, got {sched_err:?}"
    );
    let fail_snap = fail_sched_rec
        .snapshot()
        .expect("balanced spans on scheduler failure");
    let sched_failed = fail_snap
        .threads
        .values()
        .filter_map(|thread_snap| thread_snap.points.get("query.spread.cross_file"))
        .filter_map(|point_snap| point_snap.outcomes.get("failed"))
        .sum::<u64>();
    assert_eq!(
        sched_failed, 1_u64,
        "scheduler failure must record query.spread.cross_file failed=1"
    );
}

#[test]
fn shard_failure_preserves_the_budget_error() {
    let loaded = build_two_group_programs();
    let shard_err_rec = Recorder::default();
    let shard_err_svc = build_service_with_budget(
        super::factory::new(
            SelectedScheduler::<Arc<SchedulerFake>, Arc<SchedulerFake>>::Sequential(Arc::new(
                SchedulerFake::with_workers(WorkerCount::from(2_u32)),
            )),
            ShardCap::Unlimited,
            shard_err_rec.clone(),
        ),
        FailOnNthRuleBudget::new(1_usize),
    );
    let shard_err = run_two_groups(&shard_err_svc, &loaded)
        .expect_err("failing shard budget must propagate CrossFileError");
    assert!(
        matches!(shard_err, CrossFileError::MemoryRead(_)),
        "per-shard error must propagate verbatim as CrossFileError::MemoryRead, got {shard_err:?}"
    );
    let shard_snap = shard_err_rec
        .snapshot()
        .expect("balanced spans on per-shard error");
    let shard_failed = shard_snap
        .threads
        .values()
        .filter_map(|thread_snap| thread_snap.points.get("query.spread.cross_file"))
        .filter_map(|point_snap| point_snap.outcomes.get("failed"))
        .sum::<u64>();
    assert_eq!(
        shard_failed, 1_u64,
        "per-shard failure must record query.spread.cross_file failed=1"
    );
}

/// Runs six cross-file groups with the requested worker count and returns `(order, recorder)`.
fn run_six_groups_with_workers(loaded: &Programs, workers: u32) -> (Vec<(u32, u32)>, Recorder) {
    let root = RootPath::from("/repo".to_owned());
    let scope = ProjectSearchScope::Undeclared;
    let given = GivenProjectInventory::default();
    let observe = EmptyProject::default();
    let paths = SortedPaths::from(vec![
        FilePath::from("src/beta.txt".to_owned()),
        FilePath::from("src/alpha.txt".to_owned()),
    ]);
    let inv = paths.as_ref();
    let inv_files: Vec<RequestFile<'_>> = inv
        .iter()
        .enumerate()
        .map(|(idx, path)| RequestFile::Read {
            file: FileId::from(u32::try_from(idx).unwrap_or(u32::MAX)),
            path: SourcePath::from(path.as_ref()),
            bytes: FileBytes::from(&b"hello"[..]),
        })
        .collect();
    let bindings: Vec<ScanBinding> = (0_usize..6_usize)
        .map(|idx| ScanBinding {
            load: Count::from(idx),
            rule: RuleOrdinal::from(u32::try_from(idx % 2_usize).unwrap_or(0_u32)),
            slice: BindingSlice::Ordinary,
            hosted: Box::new([]),
            layout: BindingLayout::NoneNeeded,
            given: Box::new([]),
        })
        .collect();
    let closed_rules: Vec<[ClosedRule; 1]> = (0_usize..6_usize)
        .map(|idx| {
            [ClosedRule {
                binding: BindingPlace(Count::from(idx)),
                rule: RuleOrdinal::from(u32::try_from(idx % 2_usize).unwrap_or(0_u32)),
                rows: RowKeeping::EveryRow,
            }]
        })
        .collect();
    let requests: Vec<CrossFileRequest<'_, EmptyHosts, EmptyProject>> = (0_usize..6_usize)
        .map(|idx| CrossFileRequest {
            programs: loaded,
            request: RequestPlace::from(u32::try_from(idx).unwrap_or(u32::MAX)),
            inputs: ProjectInputs {
                root: &root,
                authority: ProjectAuthority::Given,
                root_check: ProjectRoot::Usable,
                inventory: inv,
                scope: &scope,
                given_inventory: &given,
            },
            observe: &observe,
            rules: &closed_rules[idx],
            inventory_files: &inv_files,
            files: &inv_files,
            hosted: &[],
        })
        .collect();

    let rec = Recorder::default();
    let sched = rayon_scheduler::new(WorkersAsked::from(workers), rec.clone());
    let svc = build_service(sched, rec.clone());
    let mut handover = svc.handover(
        ProgramSymbolsView::from(loaded).0,
        AbsentWord::Known(ProgramAbsentWordView::from(loaded).0),
        &[],
    );
    svc.receive(&mut handover);
    let mut retained = ClosedPopulations::default();
    let ans = run_six(
        &svc,
        CrossFileRun {
            requests: &requests,
            bindings: &bindings,
            registered_work: Count::from(requests.len()),
        },
        Handovers(vec![handover]),
        &mut retained,
    )
    .expect("cross-file spread succeeds");
    assert_complete_spread(&ans);
    let order = ans
        .rules
        .iter()
        .map(|entry| (u32::from(entry.request), u32::from(entry.rule)))
        .collect();
    (order, rec)
}

/// Runs six groups through a concrete `CrossFileServicePort` session.
fn run_six<C>(
    service: &C,
    run: CrossFileRun<'_, EmptyHosts, EmptyProject>,
    handovers: Handovers<MinimalStore>,
    retained: &mut ClosedPopulations<TestTable>,
) -> Result<CrossFileAnswers<TestTable>, CrossFileError>
where
    C: CrossFileServicePort<Store = MinimalStore, Instruments = Off>,
{
    C::Session::from((service, run)).cross_file(handovers, retained)
}

#[test]
fn bounded_cross_file_shards_cap_concurrency_and_match_serial_deterministically() {
    let loaded = build_two_group_programs();
    let (serial_order, _serial_rec) = run_six_groups_with_workers(&loaded, 1_u32);
    let (parallel_order, parallel_rec) = run_six_groups_with_workers(&loaded, 10_u32);

    let expected: [(u32, u32); 6] = [(0, 0), (1, 1), (2, 0), (3, 1), (4, 0), (5, 1)];
    assert_eq!(serial_order, expected);
    assert_eq!(parallel_order, expected);

    let snap = parallel_rec.snapshot().expect("balanced 10w spans");
    let shards_in: u64 = snap
        .threads
        .values()
        .filter_map(|thread_snap| thread_snap.points.get("query.spread.cross_file"))
        .filter_map(|point_snap| point_snap.counts.get("shards_in"))
        .sum();
    assert_eq!(
        shards_in, 2_u64,
        "6 groups on 10 workers must use two shards"
    );
}

#[test]
fn serial_and_parallel_dispatch_deliver_ordered_answers_and_the_shard_error() {
    let loaded = build_two_group_programs();
    let serial = Recorder::default();
    check(
        super::factory::new(
            SelectedScheduler::<Arc<SchedulerFake>, Arc<SchedulerFake>>::Sequential(Arc::new(
                SchedulerFake::with_workers(WorkerCount::from(1_u32)),
            )),
            ShardCap::Unlimited,
            serial.clone(),
        ),
        &loaded,
        &serial,
    );
    let parallel = Recorder::default();
    let scheduler = Arc::new(rayon_scheduler::new(
        WorkersAsked::from(2_u32),
        parallel.clone(),
    ));
    check(
        super::factory::new(
            SelectedScheduler::<Arc<SchedulerFake>, _>::Rayon(scheduler),
            ShardCap::Unlimited,
            parallel.clone(),
        ),
        &loaded,
        &parallel,
    );

    let snapshot = parallel.snapshot().expect("balanced Rayon dispatch");
    let jobs: u64 = snapshot
        .threads
        .values()
        .filter_map(|thread| thread.points.get("scheduler.spread"))
        .filter_map(|point| point.counts.get("jobs_in"))
        .sum();
    assert_eq!(jobs, 4, "Rayon receives two shards on both runs");
}

// Only the engine creates CrossFileJobs and decodes JobAnswers. Exercise the
// selected service through that entry and compare the decoded answers.
fn check(
    service: impl SpreadServicePort<MinimalStore> + 'static,
    loaded: &Programs,
    recorder: &Recorder,
) {
    let engine = build_service_with_budget(service, FailOnNthRuleBudget::new(2_usize));
    let answers = run_two_groups(&engine, loaded).expect("the first two rules fit");
    assert_complete_spread(&answers);
    let order: Vec<_> = answers
        .rules
        .iter()
        .map(|answer| (u32::from(answer.request), u32::from(answer.rule)))
        .collect();
    assert_eq!(order, [(0_u32, 0_u32), (1_u32, 1_u32)]);
    let failure = run_two_groups(&engine, loaded).expect_err("the next probe fails");
    assert_eq!(
        failure,
        CrossFileError::MemoryRead(ToolMessage::from("shard budget probe failed".to_owned()))
    );

    let snapshot = recorder.snapshot().expect("balanced spread calls");
    let point = &snapshot.threads[&std::thread::current().id()].points["query.spread.cross_file"];
    assert_eq!(point.calls, 2);
    assert_eq!(point.counts["shards_in"], 4);
    assert_eq!(
        point.outcomes,
        std::collections::BTreeMap::from([("completed", 1), ("failed", 1)])
    );
}

#[test]
fn closed_workers_cap_limits_cross_file_shards_independently_of_scheduler_slots() {
    let loaded = build_two_group_programs();
    let recorder = Recorder::default();
    let scheduler = Arc::new(rayon_scheduler::new(
        WorkersAsked::from(4_u32),
        recorder.clone(),
    ));
    let spread = super::factory::new::<MinimalStore, Arc<SchedulerFake>, _>(
        SelectedScheduler::Rayon(scheduler),
        ShardCap::Max(ShardCount::from(1_u32)),
        recorder.clone(),
    );
    assert_eq!(
        spread.shard_width(),
        ShardCount::from(1_u32),
        "ShardCap::Max(1) must cap cross-file width to 1 even on a 4-worker Rayon pool"
    );
    let engine = build_service_with_budget(spread, engine::budget(Off));
    let answers = run_two_groups(&engine, &loaded).expect("capped cross-file run succeeds");
    assert_complete_spread(&answers);

    let snapshot = recorder.snapshot().expect("balanced capped spread");
    let shards_in: u64 = snapshot
        .threads
        .values()
        .filter_map(|thread| thread.points.get("query.spread.cross_file"))
        .filter_map(|point| point.counts.get("shards_in"))
        .sum();
    assert_eq!(
        shards_in, 1_u64,
        "ShardCap::Max(1) must dispatch exactly 1 cross-file shard for 2 groups"
    );
}
