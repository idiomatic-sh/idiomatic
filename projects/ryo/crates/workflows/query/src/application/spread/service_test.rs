//! Behavioral proofs for the scheduler-backed spread.

use super::interface::SpreadServicePort;
use crate::inbound::use_cases::query::interface::QueryFactoryServicePort as _;
use crate::outbound::scheduler::factory::rayon as rayon_scheduler;
use crate::outbound::scheduler::fixtures::fake::{FailingSchedulerFake, SchedulerFake};
use crate::outbound::scheduler::interface::SchedulerOutboundPort;
use crate::outbound::scheduler::types::{WorkerCount, WorkersAsked};
use instrumentation::Off;
use instrumentation::recording::Recorder;
use ryo_engine::{
    AbsentWord, BindingLayout, BindingPlace, BudgetCheck, ClosedPopulations, ClosedRule,
    CrossFile as _, CrossFileEnv, CrossFileError, CrossFileParts, CrossFileRequest, CrossFileRun,
    CrossFileService, FileBytes, Handovers, MissingContribution, ProjectAuthority, ProjectInputs,
    ProjectRoot, RequestFile, RequestPlace, RowKeeping, RuleBudget, ScanBinding, UnboundedBudget,
};
use ryo_language::FileTrees;
use ryo_language::{
    FilePath, FileProject, GivenProjectInventory, LanguageConnection, LanguageError, LanguagePort,
    LinkedNames, ManifestReading, ObservedEntries, ObservedEntryState, ProjectAnswer,
    ProjectEntries, ProjectSearchScope, ProjectToRead, RootPath, SourcePath, SymbolTableService,
    ToolMessage, UnknownReasons,
};
use ryo_operators::{
    CompareService, KernelsService, OperatorCall, OperatorCatalogService, Prepare as _,
    PrepareService, RelationInput, RuleOrdinal, RunService, StepNumber, StepScope, StopsService,
};
use ryo_plan::lower::service::{LowerEnv, LowerParts};
use ryo_plan::partition::service::PartitionService;
use ryo_plan::passes::service::PassesService;
use ryo_plan::{ArgumentsService, OperatorsService, ParsersService, TextOpsService};
use ryo_plan::{
    LowerService,
    lower::interface::Lower as _,
    lower::types::{
        BindingNumber, BindingSlice, EmitSubject, Plan, PlanEmit, PlanRelation, PlannedRule,
        RelationSource, RuleEmit, WorkerRule,
    },
    partition::types::{RuleCut, RuleSlice},
};
use ryo_programs::{
    Admission, AdmittedRule, HostFiles, HostSlicing, InventoryNeed, LayoutUse, LoadEntry, Programs,
    RuleCoverage, programs,
};
use ryo_relations::{
    CatalogService, DescriptionService, TermsService,
    catalog::interface::Catalog as _,
    catalog::types::Relation,
    cells::types::FileId,
    description::types::{KindVocabularies, RelationName},
};
use ryo_symbols::intern::interface::InternServicePort as _;
use ryo_symbols::lookup::types::{FrozenDictionary, TextBytes};
use ryo_table::table::{
    schema::{ColumnNumber, Shape},
    types::{ColumnName, Count, ShapeColumn},
};
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};

use crate::domain::route::service_test::fake_store::Store as MinimalStore;

/// Empty language port for testing the scheduler-backed spread.
#[derive(Debug, Default)]
struct EmptyLanguage;

impl LanguagePort for EmptyLanguage {
    type Instruments = Off;
    fn connections(&self) -> &[LanguageConnection] {
        &[]
    }
    fn kind_vocabularies(&self) -> KindVocabularies {
        KindVocabularies(Vec::new())
    }
    fn linked(&self) -> LinkedNames {
        LinkedNames::default()
    }
    fn project(
        &self,
        _project: &ProjectToRead<'_>,
        _symbols: &mut ryo_language::Symbols,
        _rows: &mut ryo_language::ProjectFileRows,
    ) -> Result<ProjectAnswer, LanguageError> {
        Ok(ProjectAnswer::default())
    }
    fn project_entries(&self, _project: &ProjectToRead<'_>) -> ProjectEntries {
        ProjectEntries::default()
    }
    fn reads_manifest(&self, _path: &FilePath) -> ManifestReading {
        ManifestReading::NotRead
    }
    fn unknown_reasons(&self) -> UnknownReasons {
        UnknownReasons::default()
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

impl ryo_engine::CrossFileSource for EmptyProject {
    fn read_bytes(&self, _path: SourcePath<'_>) -> ryo_engine::ProjectSource {
        ryo_engine::ProjectSource::Unavailable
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

impl RuleBudget for FailOnNthRuleBudget {
    fn check(&self, _rule: RuleOrdinal) -> Result<BudgetCheck, ToolMessage> {
        let seen = self.calls.fetch_add(1_usize, Ordering::SeqCst);
        if seen >= self.fail_at {
            return Err(ToolMessage::from("shard budget probe failed".to_owned()));
        }
        Ok(BudgetCheck::Fits)
    }
}

/// Test `CrossFileEnv` wired to the scheduler-backed spread and configurable `RuleBudget`.
struct SpreadTestEnv<S, B, D, Trees>(core::marker::PhantomData<(S, B, D, Trees)>);

impl<S, B, Trees: FileTrees, D: ryo_language::Dictionaries<Instruments = Off>> CrossFileEnv
    for SpreadTestEnv<S, B, D, Trees>
where
    S: ryo_engine::CrossFileSpread<MinimalStore> + 'static,
    B: RuleBudget + 'static,
{
    type Populations = ryo_engine::ProjectPopulationFactory<
        ryo_engine::ProjectPopulationService<
            Self::Language,
            Self::Stores,
            Self::Catalog,
            Self::Description,
            Self::Symbols,
            Self::Instruments,
            Self::Projector,
            Self::Dictionaries,
        >,
    >;
    type Language = EmptyLanguage;
    type Stores = MinimalStore;
    type Host = crate::domain::route::types::RequestHosts;
    type Catalog = CatalogService;
    type Description = DescriptionService;
    type Operators = OperatorCatalogService<Off>;
    type Symbols = SymbolTableService;
    type Projector = ryo_relations::form::service::FormService<
        ryo_relations::cells::service::RowEncoder<Self::Instruments>,
        ryo_relations::row_writer::service::RowWriterService<Self::Instruments>,
        Self::Instruments,
    >;
    type Run = RunService<KernelsService<CompareService<Off>, Off, D>, StopsService<Off>, Off>;
    type Locate = Trees::Locate;
    type Spread = S;
    type Budget = B;
    type Missing = EmptyMissing;
    type Dictionaries = D;
    type Trees = Trees;
    type Instruments = Off;
}

/// Exercise the selected spread and budget through the engine's production entry.
fn build_service_with_budget<S, B>(
    spread: S,
    budget: B,
) -> CrossFileService<
    SpreadTestEnv<S, B, impl ryo_language::Dictionaries<Instruments = Off>, impl FileTrees>,
>
where
    S: ryo_engine::CrossFileSpread<MinimalStore> + 'static,
    B: RuleBudget + 'static,
{
    let run = RunService::new(
        KernelsService::new(
            &OperatorCatalogService::new(ryo_operators::OperatorItems::all(), Off),
            CompareService::new(ryo_operators::FunctionItems::all(), Off),
            ryo_symbols::factory::new(Off),
            Off,
        ),
        StopsService::new(ryo_operators::FunctionItems::all(), Off),
        Off,
    );
    let trees = ryo_language::testing::trees::factory::new(Off);
    CrossFileService::new(CrossFileParts {
        populations: ryo_engine::ProjectPopulationFactory::default(),
        dictionaries: ryo_symbols::factory::new(Off),
        trees: trees.clone(),
        language: EmptyLanguage,
        stores: MinimalStore,
        catalog: CatalogService,
        description: DescriptionService,
        operators: OperatorCatalogService::new(ryo_operators::OperatorItems::all(), Off),
        symbols: SymbolTableService,
        run,
        locate: trees.locate(),
        spread,
        budget,
        missing: EmptyMissing,
        projector: ryo_relations::form::service::FormService::new(
            ryo_relations::cells::service::RowEncoder::new(Off),
            ryo_relations::row_writer::service::RowWriterService::new(Off),
            Off,
        ),
        instruments: Off,
    })
}

/// Builds a `CrossFileService` with `UnboundedBudget`.
fn build_service<S>(
    scheduler: S,
    recorder: Recorder,
) -> CrossFileService<
    SpreadTestEnv<
        impl ryo_engine::CrossFileSpread<MinimalStore>,
        UnboundedBudget<Off>,
        impl ryo_language::Dictionaries<Instruments = Off>,
        impl FileTrees,
    >,
>
where
    S: SchedulerOutboundPort + 'static,
{
    build_service_with_budget(
        crate::factory::new((scheduler, recorder)).spread(),
        UnboundedBudget::new(Off),
    )
}

/// Resolve the relation through the same catalog used to shape the prepared base.
fn file_package_name() -> RelationName {
    RelationName::from(<&str>::from(CatalogService.name(Relation::FilePackage)).to_owned())
}

/// Builds one admitted cross-file [`LoadEntry`] for `rule` from `prepared`.
fn make_cross_file_entry(rule: RuleOrdinal, prepared: ryo_operators::PreparedProgram) -> LoadEntry {
    LoadEntry {
        rule,
        result: Ok(AdmittedRule {
            plan: prepared,
            bases: Box::from([ryo_programs::ProgramBase {
                name: file_package_name(),
                input: RelationInput::from(0_u32),
                node: ryo_operators::PlanNodeId::from(0_u32),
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
struct TestLowerEnv {
    /// Source of relation descriptions.
    catalog: CatalogService,
    /// Operators available for logical merging.
    operators: OperatorCatalogService<Recorder>,
    /// Recorder for merge and normalization.
    instruments: Recorder,
}
impl LowerEnv for TestLowerEnv {
    type Expand = ryo_plan::ExpansionService<
        CatalogService,
        OperatorCatalogService<Recorder>,
        ArgumentsService<Recorder>,
        OperatorsService<
            ArgumentsService<Recorder>,
            ParsersService<ArgumentsService<Recorder>, Recorder>,
            TextOpsService<
                ArgumentsService<Recorder>,
                ParsersService<ArgumentsService<Recorder>, Recorder>,
                Recorder,
            >,
            Recorder,
        >,
        Recorder,
    >;
    type KindCheck = ryo_plan::KindCheckService<CatalogService, CompareService<Recorder>, Recorder>;
    type Typing = ryo_plan::TypingService<
        CatalogService,
        DescriptionService,
        TermsService,
        ryo_plan::factory::QuerySessions<Recorder>,
    >;
    type Passes = PassesService<Recorder>;
    type Partition = PartitionService<Recorder>;
    type Instruments = Recorder;
}

impl ryo_plan::lower::interface::MergeSessionsServicePort for TestLowerEnv {
    fn merge(&self) -> impl ryo_plan::lower::interface::MergeServicePort {
        let normalization = ryo_plan::factory::new(&self.instruments).canonical();
        ryo_plan::factory::new((
            &self.catalog,
            &self.operators,
            &self.instruments,
            normalization,
        ))
        .merge()
    }
}

fn build_test_lower(rec: &Recorder) -> LowerService<TestLowerEnv> {
    ryo_plan::factory::new(LowerParts {
        sessions: TestLowerEnv {
            catalog: CatalogService,
            operators: OperatorCatalogService::new(
                ryo_operators::OperatorItems::all(),
                rec.clone(),
            ),
            instruments: rec.clone(),
        },
        expand: {
            let arguments = ArgumentsService::new(rec.clone());
            let parsers = ParsersService::new(arguments.clone(), rec.clone());
            let text = TextOpsService::new(arguments.clone(), parsers.clone(), rec.clone());
            let calls = OperatorsService::new(arguments.clone(), parsers, text, rec.clone());
            ryo_plan::ExpansionService::new(
                CatalogService,
                OperatorCatalogService::new(ryo_operators::OperatorItems::all(), rec.clone()),
                arguments,
                calls,
                rec.clone(),
            )
        },
        kind_check: ryo_plan::KindCheckService::new(
            CatalogService,
            CompareService::new(ryo_operators::FunctionItems::all(), rec.clone()),
            rec.clone(),
        ),
        typing: ryo_plan::factory::new((
            CatalogService,
            DescriptionService,
            TermsService,
            ryo_plan::factory::QuerySessions(rec.clone()),
        ))
        .typing(),
        passes: PassesService::new(rec.clone()),
        partition: PartitionService::new(rec.clone()),
        instruments: rec.clone(),
    })
    .lower()
}

fn build_two_group_programs() -> Programs {
    let rec = Recorder::default();
    let lower = build_test_lower(&rec);
    let prepare = PrepareService::new(
        KernelsService::new(
            &OperatorCatalogService::new(ryo_operators::OperatorItems::all(), rec.clone()),
            CompareService::new(ryo_operators::FunctionItems::all(), rec.clone()),
            ryo_symbols::factory::new(rec.clone()),
            rec.clone(),
        ),
        ryo_symbols::factory::new(rec.clone()),
        rec,
    );

    let dict_service = ryo_symbols::factory::new(Off);
    let mut dict = dict_service.layer(&FrozenDictionary::default());
    let _empty = dict_service.intern(&mut dict, TextBytes::from(&[][..]));
    let absent = dict_service.reserve(&mut dict, TextBytes::from(&[][..]));
    let cols: Vec<ShapeColumn> = CatalogService
        .columns(Relation::FilePackage)
        .iter()
        .map(|&column| ShapeColumn {
            name: ColumnName::from(<&str>::from(CatalogService.column_name(column)).to_owned()),
            kind: CatalogService.kind(column),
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
    let plan = Plan {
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
            let prepared = lower.logical(&plan, &worker, |logical, _step_nodes| {
                prepare
                    .prepare(logical, &[], &mut dict)
                    .expect("prepare project-only rule")
            });
            make_cross_file_entry(planned.rule, prepared)
        })
        .collect();
    let frozen = dict_service.freeze(dict);
    programs(frozen, absent, vec![plan], entries)
}

/// A completed scheduler invocation can still contain per-rule refusals.
fn assert_complete_spread(answers: &ryo_engine::CrossFileAnswers<MinimalStore>) {
    assert!(answers.unread.is_empty());
    assert_eq!(answers.dependencies.len(), answers.rules.len());
    for (dep, rule) in answers.dependencies.iter().zip(&answers.rules) {
        assert_eq!(dep.request, rule.request);
        assert!(dep.consulted.is_empty() && dep.observed.is_empty());
    }
    for result in &answers.rules {
        assert!(
            matches!(&result.answer, ryo_engine::RuleAnswer::Empty { partial } if partial.is_empty())
                && result.skipped.is_empty()
                && result.partial.is_empty(),
            "a completed shard must deliver the expected complete answer, got {result:?}",
        );
    }
}

/// Runs a non-empty two-group cross-file batch through `service`.
fn run_two_groups<S, B>(
    service: &CrossFileService<
        SpreadTestEnv<S, B, impl ryo_language::Dictionaries<Instruments = Off>, impl FileTrees>,
    >,
    loaded: &Programs,
) -> Result<ryo_engine::CrossFileAnswers<MinimalStore>, CrossFileError>
where
    S: ryo_engine::CrossFileSpread<MinimalStore> + 'static,
    B: RuleBudget + 'static,
{
    let root = RootPath::from("/repo".to_owned());
    let scope = ProjectSearchScope::Undeclared;
    let given = GivenProjectInventory::default();
    let observe = EmptyProject::default();
    let paths = crate::SortedPaths::from(vec![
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
        CrossFileRequest::<crate::domain::route::types::RequestHosts, EmptyProject> {
            programs: loaded,
            request: RequestPlace::from(0_u32),
            inputs: ProjectInputs {
                root: &root,
                authority: ProjectAuthority::Given,
                root_check: ProjectRoot::Usable,
                inventory: inv,
                scope: &scope,
                given_inventory: &given,
                observe: &observe,
            },
            rules: &closed_rules_a,
            inventory_files: &inv_files,
            files: &inv_files,
            hosted: &[],
        },
        CrossFileRequest::<crate::domain::route::types::RequestHosts, EmptyProject> {
            programs: loaded,
            request: RequestPlace::from(1_u32),
            inputs: ProjectInputs {
                root: &root,
                authority: ProjectAuthority::Given,
                root_check: ProjectRoot::Usable,
                inventory: inv,
                scope: &scope,
                given_inventory: &given,
                observe: &observe,
            },
            rules: &closed_rules_b,
            inventory_files: &inv_files,
            files: &inv_files,
            hosted: &[],
        },
    ];
    let mut handover = service.handover(
        ryo_programs::symbols(loaded),
        AbsentWord::Known(ryo_programs::absent_word(loaded)),
        &[],
    );
    service.receive(&mut handover);
    let mut retained = ClosedPopulations::new();
    service.cross_file(
        CrossFileRun {
            requests: &requests,
            bindings: &bindings,
            registered_work: Count::from(requests.len()),
        },
        Handovers(vec![handover]),
        &mut retained,
    )
}

#[test]
fn empty_cross_file_run_completes_cleanly_and_records_points() {
    let recorder = Recorder::default();
    let service = build_service(
        SchedulerFake::with_workers(WorkerCount::from(2_u32)),
        recorder.clone(),
    );
    let mut retained = ClosedPopulations::new();
    let run = CrossFileRun::<crate::domain::route::types::RequestHosts, EmptyProject> {
        requests: &[],
        bindings: &[],
        registered_work: Count::from(0_usize),
    };
    let answer = service
        .cross_file(run, Handovers(Vec::new()), &mut retained)
        .expect("empty cross-file run must succeed");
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
    let run_two = CrossFileRun::<crate::domain::route::types::RequestHosts, EmptyProject> {
        requests: &[],
        bindings: &[],
        registered_work: Count::from(0_usize),
    };
    let empty_fail = failing_service
        .cross_file(run_two, Handovers(Vec::new()), &mut retained)
        .expect("zero-group cross-file run completes without invoking scheduler");
    assert!(
        empty_fail.rules.is_empty(),
        "zero-group run produces no answers"
    );
}

#[test]
fn two_groups_keep_request_order_with_rayon_and_serial_schedulers() {
    let loaded = build_two_group_programs();

    let rayon_rec = Recorder::default();
    let scheduler_rec = Recorder::default();
    let rayon_sched = rayon_scheduler(WorkersAsked::from(4_u32), scheduler_rec.clone());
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
            SchedulerFake::with_workers(WorkerCount::from(2_u32)),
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

fn run_six_groups_with_workers(loaded: &Programs, workers: u32) -> (Vec<(u32, u32)>, Recorder) {
    let root = RootPath::from("/repo".to_owned());
    let scope = ProjectSearchScope::Undeclared;
    let given = GivenProjectInventory::default();
    let observe = EmptyProject::default();
    let paths = crate::SortedPaths::from(vec![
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
    let requests: Vec<
        CrossFileRequest<'_, crate::domain::route::types::RequestHosts, EmptyProject>,
    > = (0_usize..6_usize)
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
                observe: &observe,
            },
            rules: &closed_rules[idx],
            inventory_files: &inv_files,
            files: &inv_files,
            hosted: &[],
        })
        .collect();

    let rec = Recorder::default();
    let sched = rayon_scheduler(WorkersAsked::from(workers), rec.clone());
    let svc = build_service(sched, rec.clone());
    let mut handover = svc.handover(
        ryo_programs::symbols(loaded),
        AbsentWord::Known(ryo_programs::absent_word(loaded)),
        &[],
    );
    svc.receive(&mut handover);
    let mut retained = ClosedPopulations::new();
    let ans = svc
        .cross_file(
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
            SchedulerFake::with_workers(WorkerCount::from(1_u32)),
            serial.clone(),
        ),
        &loaded,
        &serial,
    );
    let parallel = Recorder::default();
    let scheduler = rayon_scheduler(WorkersAsked::from(2_u32), parallel.clone());
    check(
        super::factory::new(scheduler, parallel.clone()),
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
