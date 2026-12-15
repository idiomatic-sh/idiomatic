//! Integration unit tests for `CrossFileService` across `project_population`, `receive`, and
//! `cross_file`.

use super::concepts::missing::interface::MissingContribution;
use super::concepts::population::types::ClosedPopulations;
use super::concepts::spread::interface::CrossFileSpread;
use super::concepts::spread::service::SerialSpread;
use super::concepts::spread::types::{CrossFileJobs, JobAnswers};
use super::errors::CrossFileError;
use super::interface::CrossFileServicePort;
use super::interface::RuleBudgetServicePort;
use super::service::{CrossFileEnv, CrossFileParts};
use super::types::{
    BudgetCheck, ClosedRule, CrossFileRequest, CrossFileRun, Handovers, ProjectAuthority,
    ProjectInputs, ProjectReach, ProjectRoot, RequestFile, ShardCount, ShardOrdinal,
};
use crate::scan::concepts::answers::types::{AbsentWord, RowKeeping};
use crate::scan::concepts::crossing_origins::types::{CarriedInput, CutFrontier};
use crate::scan::concepts::file_relations::interface::HostTables;
use crate::scan::concepts::outcomes::types::{BindingPlace, RuleAnswer};
use crate::scan::errors::FileRefusal;
use crate::scan::interface::CrossFileSink as _;
use crate::scan::service_test::fake_store::Store;
use crate::scan::types::{BindingLayout, FileBytes, RequestPlace, ScanBinding};
use crate::selection::interface::SelectionServicePort as _;
use instrumentation::Off;
use ryo_language::{
    DependencyFingerprint, EntryObservation, FilePath, FileProject, GivenProjectInventory,
    LanguageConnection, LanguageError, LanguagePort, LinkedNames, ManifestReading, ObservedEntries,
    ObservedEntryState, ProjectAnswer, ProjectDependency, ProjectDependencyState, ProjectEntries,
    ProjectSearchScope, ProjectToRead, RefusedManifest, RootPath, SourcePath, SymbolTableService,
    Symbols, ToolMessage, UnknownReasons,
};
use ryo_operators::prefix::interface::PrefixServicePort;
use ryo_operators::worker::interface::WorkerServicePort as _;
use ryo_operators::{
    CompareService, HostedNumber, KernelsService, OperatorCatalogService, PlanNodeId,
    PreparedProgram, RelationInput, RuleOrdinal, RunService, StepNumber, StepScope, StopsService,
};
use ryo_plan::{
    lower::types::{BindingSlice, EmitSubject, Plan, PlanEmit, PlannedRule, RuleEmit},
    partition::types::{Cut, RuleCut, RuleSlice},
};
use ryo_programs::{
    Admission, AdmittedRule, HostFiles, HostSlicing, InventoryNeed, LayoutUse, LoadEntry,
    ProgramBase, Programs, RuleCoverage,
};
use ryo_relations::{
    CatalogService, DescriptionService,
    cells::types::FileId,
    description::types::{KindVocabularies, LanguageName, RelationName},
};
use ryo_symbols::lookup::types::FrozenDictionary;
use ryo_symbols::lookup::types::TextId;
use ryo_tree::trees::interface::TreesServicePort as _;

use ryo_table::table::{
    schema::{ColumnNumber, Shape},
    types::Count,
};
use std::collections::HashMap;
use std::path::Path;

type TestStore = Store;
type TestStores = Store;

struct TestHost;
impl HostTables for TestHost {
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

struct TestLang(std::sync::Arc<std::sync::atomic::AtomicUsize>);
impl LanguagePort for TestLang {
    type Instruments = Off;
    fn connections(&self) -> &[LanguageConnection] {
        &[]
    }
    fn kind_vocabularies(&self) -> KindVocabularies {
        KindVocabularies(Vec::new())
    }
    fn linked(&self) -> LinkedNames {
        LinkedNames(Vec::new())
    }
    fn project(
        &self,
        project: &ProjectToRead<'_>,
        _: &mut Symbols,
        _: &mut ryo_language::ProjectFileRows,
    ) -> Result<ProjectAnswer, LanguageError> {
        Ok(ProjectAnswer {
            refused: vec![RefusedManifest {
                language: LanguageName::from("lang".to_owned()),
                path: FilePath::from("bad.cfg".to_owned()),
                reason: ToolMessage::from("syntax fault".to_owned()),
            }],
            unlisted: Vec::new(),
            consulted: vec![ProjectDependency {
                path: FilePath::from("unlisted.cfg".to_owned()),
                state: ProjectDependencyState::Present(DependencyFingerprint::from(7_u128)),
            }],
            observed_entries: project.observed_entries.as_slice().to_vec(),
        })
    }
    fn project_entries(&self, _: &ProjectToRead<'_>) -> ProjectEntries {
        ProjectEntries(vec![FilePath::from("unlisted.cfg".to_owned())])
    }
    fn reads_manifest(&self, _: &FilePath) -> ManifestReading {
        ManifestReading::NotRead
    }
    fn unknown_reasons(&self) -> UnknownReasons {
        UnknownReasons(Vec::new())
    }
}

struct TestMissing;
impl MissingContribution for TestMissing {
    fn missing_contribution(&self, _: &RootPath, path: &FilePath) -> ToolMessage {
        ToolMessage::from(format!("missing {}", path.as_ref()))
    }
}

type TestRunService<Prefix, D> =
    RunService<KernelsService<CompareService<Off>, Off, D>, StopsService<Off, Prefix>, Off>;

struct TwoShardSpread;
impl CrossFileSpread<TestStore> for TwoShardSpread {
    fn spread(
        &self,
        jobs: CrossFileJobs<
            impl Fn(ShardOrdinal, ShardCount) -> Result<JobAnswers<TestStore>, CrossFileError> + Sync,
        >,
    ) -> Result<JobAnswers<TestStore>, CrossFileError> {
        let mut all = JobAnswers::new();
        all.append(jobs.run_shard(ShardOrdinal::from(1_u32), ShardCount::from(2_u32))?);
        all.append(jobs.run_shard(ShardOrdinal::from(0_u32), ShardCount::from(2_u32))?);
        Ok(all)
    }
}

struct RefusingBudget;
impl RuleBudgetServicePort for RefusingBudget {
    fn check(&self, rule: RuleOrdinal) -> Result<BudgetCheck, ToolMessage> {
        if rule == RuleOrdinal::from(0_u32) {
            Ok(BudgetCheck::Exceeds)
        } else {
            Ok(BudgetCheck::Fits)
        }
    }
}

struct RecordingBuilder<T> {
    inner: T,
    builds: std::sync::Arc<std::sync::atomic::AtomicUsize>,
}

impl<B, F, C, D, S, I, P, W> From<crate::PopulationParts<TestLang, F, C, D, S, I, P, W>>
    for RecordingBuilder<B>
where
    B: From<crate::PopulationParts<TestLang, F, C, D, S, I, P, W>>,
{
    fn from(parts: crate::PopulationParts<TestLang, F, C, D, S, I, P, W>) -> Self {
        Self {
            builds: std::sync::Arc::clone(&parts.language.0),
            inner: B::from(parts),
        }
    }
}

impl<T: crate::BuildPopulation> crate::BuildPopulation for RecordingBuilder<T> {
    type Population = T::Population;
    type Instruments = T::Instruments;

    fn build_project_population<O>(
        &self,
        programs: &Programs,
        selected: &[RuleOrdinal],
        inputs: &ProjectInputs<'_, O>,
    ) -> Self::Population
    where
        O: FileProject,
    {
        let _previous = self
            .builds
            .fetch_add(1_usize, std::sync::atomic::Ordering::Relaxed);
        self.inner
            .build_project_population(programs, selected, inputs)
    }

    fn supports_in_visit(
        &self,
        inventory: &[FilePath],
        in_visit: &[ryo_relations::catalog::types::Relation],
    ) -> ryo_tree::tree_read::types::Presence {
        self.inner.supports_in_visit(inventory, in_visit)
    }
}

struct TestEnv<Prefix, Sp, B, D, T>(std::marker::PhantomData<(Prefix, Sp, B, D, T)>);
impl<
    Sp,
    B,
    D: ryo_symbols::intern::interface::InternServicePort<Instruments = Off>,
    T: ryo_tree::trees::interface::TreesServicePort,
    Prefix: PrefixServicePort,
> CrossFileEnv for TestEnv<Prefix, Sp, B, D, T>
where
    Sp: CrossFileSpread<TestStore>,
    B: RuleBudgetServicePort,
{
    type Populations = crate::ProjectPopulationFactory<
        RecordingBuilder<
            crate::ProjectPopulationService<
                Self::Language,
                Self::Stores,
                Self::Catalog,
                Self::Description,
                Self::Symbols,
                Self::Instruments,
                Self::Projector,
                Self::Dictionaries,
            >,
        >,
    >;
    type Language = TestLang;
    type Stores = TestStores;
    type Host = TestHost;
    type Catalog = CatalogService;
    type Description = DescriptionService;
    type Operators = OperatorCatalogService<Off>;
    type Symbols = SymbolTableService;
    type Projector = ryo_relations::form::service::FormService<
        ryo_relations::cells::service::RowEncoder<Self::Instruments>,
        ryo_relations::row_writer::service::RowWriterService<Self::Instruments>,
        Self::Instruments,
    >;
    type Run = TestRunService<Prefix, D>;
    type Locate = T::Locate;
    type Spread = Sp;
    type Budget = B;
    type Missing = TestMissing;
    type Instruments = Off;
    type Dictionaries = D;
    type Trees = T;
}

struct TestObs(ProjectSearchScope);
impl FileProject for TestObs {
    fn entry(&self, _: &Path) -> ObservedEntryState {
        ObservedEntryState::File
    }
    fn entries(&self, paths: &[FilePath]) -> ObservedEntries {
        ObservedEntries::new(
            paths
                .iter()
                .map(|path| EntryObservation {
                    path: path.clone(),
                    state: ObservedEntryState::File,
                })
                .collect(),
        )
    }
    fn search_scope(&self) -> &ProjectSearchScope {
        &self.0
    }
}

impl super::concepts::source_read::interface::CrossFileSource for TestObs {
    fn read_bytes(
        &self,
        _path: SourcePath<'_>,
    ) -> super::concepts::source_read::types::ProjectSource {
        super::concepts::source_read::types::ProjectSource::Unavailable
    }
}

fn make_rule(binding: usize, rule: u32) -> ClosedRule {
    ClosedRule {
        binding: BindingPlace(Count::from(binding)),
        rule: RuleOrdinal::from(rule),
        rows: RowKeeping::EveryRow,
    }
}

fn make_binding(rule: u32) -> ScanBinding {
    ScanBinding {
        load: Count::from(0_usize),
        rule: RuleOrdinal::from(rule),
        slice: BindingSlice::Ordinary,
        hosted: Box::new([]),
        layout: BindingLayout::NoneNeeded,
        given: Box::new([]),
    }
}

fn make_service<Sp, B>(
    spread: Sp,
    budget: B,
    populations: std::sync::Arc<std::sync::atomic::AtomicUsize>,
) -> impl CrossFileServicePort<Store = TestStore, Stores = TestStores, Host = TestHost, Instruments = Off>
where
    Sp: CrossFileSpread<TestStore>,
    B: RuleBudgetServicePort,
{
    let trees = crate::scan::service_test::fake_store::trees(Off);
    crate::factory::new(CrossFileParts::<TestEnv<_, Sp, B, _, _>> {
        populations: crate::ProjectPopulationFactory::default(),
        dictionaries: ryo_symbols::factory::new(Off),
        trees: trees.clone(),
        language: TestLang(populations),
        stores: Store::default(),
        catalog: CatalogService,
        description: DescriptionService,
        operators: crate::scan::service_test::test_catalog(),
        symbols: SymbolTableService,
        run: RunService::new(
            crate::scan::service_test::kernels_with(ryo_symbols::factory::new(Off)),
            StopsService::new(
                ryo_operators::FunctionItems::all(),
                ryo_operators::factory::new(Off, trees.lookup().clone()).prefix(),
                Off,
            ),
            Off,
        ),
        locate: trees.locate(),
        spread,
        budget,
        missing: TestMissing,
        projector: ryo_relations::form::service::FormService::new(
            ryo_relations::cells::service::RowEncoder::new(Off),
            ryo_relations::row_writer::service::RowWriterService::new(Off),
            Off,
        ),
        instruments: Off,
    })
    .cross_file()
}

fn make_programs(rule_count: u32) -> Programs {
    let mut planned_rules = Vec::new();
    let mut indices = HashMap::new();
    let mut entries = Vec::new();
    for idx in 0_u32..rule_count {
        let ord = RuleOrdinal::from(idx);
        let _prev = indices.insert(ord, Count::from(usize::try_from(idx).unwrap_or(0)));
        planned_rules.push(PlannedRule {
            rule: ord,
            steps: Vec::new(),
            emit: RuleEmit::Written(PlanEmit {
                step: StepNumber::from(0_usize),
                subject: EmitSubject::from("file".to_owned()),
                key: Vec::new(),
                subject_column: ColumnNumber::from(0_u32),
            }),
            cut: RuleCut::Split(Cut {
                steps: Vec::new(),
                crossing: Vec::new(),
                emit: StepScope::CrossFile,
            }),
            slice: RuleSlice::Unsliced,
            scopes: Vec::new(),
        });
        entries.push(LoadEntry {
            rule: ord,
            result: Ok(AdmittedRule {
                plan: PreparedProgram::default(),
                bases: Box::from([ProgramBase {
                    name: RelationName::from("package-dependency".to_owned()),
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
                        reads: Box::new([]),
                        negative_file: Box::new([]),
                        negative_project: Box::new([]),
                    },
                )],
            }),
        });
    }
    let catalog = Plan {
        relations: Vec::new(),
        rules: planned_rules,
        unplanned: Vec::new(),
        indices,
    };
    ryo_programs::programs(
        FrozenDictionary::default(),
        TextId::from(0_u32),
        vec![catalog],
        entries,
    )
}

#[test]
fn cross_file_service_handles_refused_root_withheld_dependencies_spread_and_budget() {
    let populations = std::sync::Arc::new(std::sync::atomic::AtomicUsize::default());
    let svc = make_service(
        SerialSpread::new(Off),
        crate::factory::new(Off).budget(),
        std::sync::Arc::clone(&populations),
    );
    assert_eq!(
        populations.load(std::sync::atomic::Ordering::Relaxed),
        0_usize
    );
    check(&svc, &populations);
}
fn check(
    svc: &impl CrossFileServicePort<
        Store = TestStore,
        Stores = TestStores,
        Host = TestHost,
        Instruments = Off,
    >,
    populations: &std::sync::atomic::AtomicUsize,
) {
    use super::concepts::carry::types::FinalizeState;
    let progs = make_programs(2_u32);
    let root = RootPath::from("/repo".to_owned());
    let scope = ProjectSearchScope::Undeclared;
    let given = GivenProjectInventory::default();
    let obs = TestObs(scope.clone());
    let inv = [FilePath::from("a.txt".to_owned())];
    let mk_inputs = |root_check| test_inputs(&root, &inv, &scope, &given, &obs, root_check);
    let pop = svc.project_population(
        &progs,
        &[RuleOrdinal::from(0_u32)],
        mk_inputs(ProjectRoot::Refused(ToolMessage::from(
            "root missing".to_owned(),
        ))),
    );
    assert_eq!(
        populations.load(std::sync::atomic::Ordering::Relaxed),
        1_usize
    );
    assert_eq!(
        pop.per_file(RuleOrdinal::from(0_u32)),
        ProjectReach::WholeProject
    );

    let mut handover = svc.handover(&FrozenDictionary::default(), AbsentWord::Missing, &[]);
    assert_eq!(handover.record_count(), Count::from(0_usize));
    assert_eq!(handover.dispatched_requests.len(), 0_usize);
    svc.file(&mut handover).frontier(
        FileId::from(0_u32),
        BindingPlace(Count::from(0_usize)),
        RequestPlace::from(5_u32),
        CutFrontier::Rows {
            inputs: &[CarriedInput::Empty],
            partial: &[],
        },
    );
    assert_eq!(handover.dispatched_requests.len(), 1_usize);
    assert_eq!(handover.finalized, FinalizeState::Open);
    svc.receive(&mut handover);
    assert_eq!(handover.finalized, FinalizeState::Finalized);

    let bindings = [make_binding(0_u32), make_binding(1_u32)];
    let rules = [make_rule(0_usize, 0_u32), make_rule(1_usize, 1_u32)];
    let inv_files = [RequestFile::Read {
        file: FileId::from(0_u32),
        path: SourcePath::from("a.txt"),
        bytes: FileBytes::from(&b"hi"[..]),
    }];
    let reqs = [CrossFileRequest::<TestHost, TestObs> {
        programs: &progs,
        request: RequestPlace::from(5_u32),
        inputs: mk_inputs(ProjectRoot::Usable),
        rules: &rules,
        inventory_files: &inv_files,
        files: &[],
        hosted: &[],
    }];
    let mut retained = ClosedPopulations::new();
    let answers = svc
        .cross_file(
            CrossFileRun {
                requests: &reqs,
                bindings: &bindings,
                registered_work: Count::from(2_usize),
            },
            Handovers(vec![handover]),
            &mut retained,
        )
        .expect("cross_file succeeds");
    assert_eq!(answers.rules.len(), 2_usize);
    assert_eq!(answers.rules[0].request, RequestPlace::from(5_u32));
    assert!(matches!(answers.rules[0].answer, RuleAnswer::Empty { .. }));
    assert_eq!(answers.rules[0].partial.len(), 1_usize);
    assert_eq!(answers.dependencies.len(), 1_usize);
    assert_eq!(answers.unread.len(), 1_usize);

    // Multi-shard spread restores original rule order; budget refuses only rule 0.
    let sharded = make_service(TwoShardSpread, RefusingBudget, std::sync::Arc::default());
    let b_ans = sharded
        .cross_file(
            CrossFileRun {
                requests: &reqs,
                bindings: &bindings,
                registered_work: Count::from(128_usize),
            },
            Handovers(Vec::new()),
            &mut retained,
        )
        .expect("sharded + budget succeeds");
    assert_eq!(b_ans.rules[0].rule, RuleOrdinal::from(0_u32));
    assert_eq!(b_ans.rules[1].rule, RuleOrdinal::from(1_u32));
    assert!(matches!(
        b_ans.rules[0].answer,
        RuleAnswer::Refused(FileRefusal::OverBudget)
    ));
    assert!(matches!(b_ans.rules[1].answer, RuleAnswer::Empty { .. }));
}

struct CountingLang {
    calls: std::sync::Arc<std::sync::atomic::AtomicUsize>,
    refuse_relation: Option<ryo_relations::catalog::types::Relation>,
}

impl LanguagePort for CountingLang {
    type Instruments = Off;
    fn connections(&self) -> &[LanguageConnection] {
        &[]
    }
    fn kind_vocabularies(&self) -> KindVocabularies {
        KindVocabularies(Vec::new())
    }
    fn linked(&self) -> LinkedNames {
        LinkedNames(Vec::new())
    }
    fn project(
        &self,
        project: &ProjectToRead<'_>,
        _: &mut Symbols,
        _: &mut ryo_language::ProjectFileRows,
    ) -> Result<ProjectAnswer, LanguageError> {
        let _prev = self
            .calls
            .fetch_add(1_usize, std::sync::atomic::Ordering::AcqRel);
        let refused = if self
            .refuse_relation
            .is_some_and(|rel| project.wanted.contains(&rel))
        {
            vec![RefusedManifest {
                language: LanguageName::from("lang".to_owned()),
                path: FilePath::from("bad.cfg".to_owned()),
                reason: ToolMessage::from("manifest failed".to_owned()),
            }]
        } else {
            Vec::new()
        };
        Ok(ProjectAnswer {
            refused,
            unlisted: Vec::new(),
            consulted: Vec::new(),
            observed_entries: project.observed_entries.as_slice().to_vec(),
        })
    }
    fn project_entries(&self, _: &ProjectToRead<'_>) -> ProjectEntries {
        ProjectEntries(Vec::new())
    }
    fn reads_manifest(&self, _: &FilePath) -> ManifestReading {
        ManifestReading::NotRead
    }
    fn unknown_reasons(&self) -> UnknownReasons {
        UnknownReasons(Vec::new())
    }
}

struct CountingEnv<Prefix, D, T, B>(std::marker::PhantomData<(Prefix, D, T, B)>);
impl<
    D: ryo_symbols::intern::interface::InternServicePort<Instruments = Off>,
    T: ryo_tree::trees::interface::TreesServicePort,
    Prefix: PrefixServicePort,
    B: RuleBudgetServicePort,
> CrossFileEnv for CountingEnv<Prefix, D, T, B>
{
    type Populations = crate::ProjectPopulationFactory<
        crate::ProjectPopulationService<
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
    type Language = CountingLang;
    type Stores = TestStores;
    type Host = TestHost;
    type Catalog = CatalogService;
    type Description = DescriptionService;
    type Operators = OperatorCatalogService<Off>;
    type Symbols = SymbolTableService;
    type Projector = ryo_relations::form::service::FormService<
        ryo_relations::cells::service::RowEncoder<Self::Instruments>,
        ryo_relations::row_writer::service::RowWriterService<Self::Instruments>,
        Self::Instruments,
    >;
    type Run = TestRunService<Prefix, D>;
    type Locate = T::Locate;
    type Spread = SerialSpread<Off>;
    type Budget = B;
    type Missing = TestMissing;
    type Instruments = Off;
    type Dictionaries = D;
    type Trees = T;
}

pub(super) fn make_programs_with_bases(base_names: &[&str]) -> Programs {
    let mut planned_rules = Vec::new();
    let mut indices = HashMap::new();
    let mut entries = Vec::new();
    for (idx, &base_name) in base_names.iter().enumerate() {
        let ord = RuleOrdinal::from(u32::try_from(idx).unwrap_or(u32::MAX));
        let _prev = indices.insert(ord, Count::from(idx));
        planned_rules.push(PlannedRule {
            rule: ord,
            steps: Vec::new(),
            emit: RuleEmit::Written(PlanEmit {
                step: StepNumber::from(0_usize),
                subject: EmitSubject::from("file".to_owned()),
                key: Vec::new(),
                subject_column: ColumnNumber::from(0_u32),
            }),
            cut: RuleCut::Split(Cut {
                steps: Vec::new(),
                crossing: Vec::new(),
                emit: StepScope::CrossFile,
            }),
            slice: RuleSlice::Unsliced,
            scopes: Vec::new(),
        });
        entries.push(LoadEntry {
            rule: ord,
            result: Ok(AdmittedRule {
                plan: PreparedProgram::default(),
                bases: Box::from([ProgramBase {
                    name: RelationName::from(base_name.to_owned()),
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
                        reads: Box::new([]),
                        negative_file: Box::new([]),
                        negative_project: Box::new([]),
                    },
                )],
            }),
        });
    }
    let catalog = Plan {
        relations: Vec::new(),
        rules: planned_rules,
        unplanned: Vec::new(),
        indices,
    };
    ryo_programs::programs(
        FrozenDictionary::default(),
        TextId::from(0_u32),
        vec![catalog],
        entries,
    )
}

fn make_counting_service(
    refuse_relation: Option<ryo_relations::catalog::types::Relation>,
) -> (
    impl CrossFileServicePort<
        Store = TestStore,
        Stores = TestStores,
        Host = TestHost,
        Instruments = Off,
    >,
    std::sync::Arc<std::sync::atomic::AtomicUsize>,
) {
    let calls = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0_usize));
    let trees = crate::scan::service_test::fake_store::trees(Off);
    let svc = crate::factory::new(CrossFileParts::<CountingEnv<_, _, _, _>> {
        populations: crate::ProjectPopulationFactory::default(),
        dictionaries: ryo_symbols::factory::new(Off),
        trees: trees.clone(),
        language: CountingLang {
            calls: std::sync::Arc::clone(&calls),
            refuse_relation,
        },
        stores: Store::default(),
        catalog: CatalogService,
        description: DescriptionService,
        operators: crate::scan::service_test::test_catalog(),
        symbols: SymbolTableService,
        run: RunService::new(
            crate::scan::service_test::kernels_with(ryo_symbols::factory::new(Off)),
            StopsService::new(
                ryo_operators::FunctionItems::all(),
                ryo_operators::factory::new(Off, trees.lookup().clone()).prefix(),
                Off,
            ),
            Off,
        ),
        locate: trees.locate(),
        spread: SerialSpread::new(Off),
        budget: crate::factory::new(Off).budget(),
        missing: TestMissing,
        projector: ryo_relations::form::service::FormService::new(
            ryo_relations::cells::service::RowEncoder::new(Off),
            ryo_relations::row_writer::service::RowWriterService::new(Off),
            Off,
        ),
        instruments: Off,
    })
    .cross_file();
    (svc, calls)
}

#[test]
fn coalesced_closed_population_runs_once_and_falls_back_on_refusal() {
    let progs = make_programs_with_bases(&["file-package", "package-dependency"]);
    let root = RootPath::from("/repo".to_owned());
    let scope = ProjectSearchScope::Undeclared;
    let given = GivenProjectInventory::default();
    let obs = TestObs(scope.clone());
    let inv = [FilePath::from("a.txt".to_owned())];
    let inv_files = [RequestFile::Read {
        file: FileId::from(0_u32),
        path: SourcePath::from("a.txt"),
        bytes: FileBytes::from(&b"hi"[..]),
    }];
    let bindings = [make_binding(0_u32), make_binding(1_u32)];
    let r0 = [make_rule(0_usize, 0_u32)];
    let r1 = [make_rule(1_usize, 1_u32)];
    let mk_req = |place, rules| CrossFileRequest::<TestHost, TestObs> {
        programs: &progs,
        request: RequestPlace::from(place),
        inputs: ProjectInputs {
            root: &root,
            authority: ProjectAuthority::Given,
            root_check: ProjectRoot::Usable,
            inventory: &inv,
            scope: &scope,
            given_inventory: &given,
            observe: &obs,
        },
        rules,
        inventory_files: &inv_files,
        files: &[],
        hosted: &[],
    };
    let reqs = [mk_req(0_u32, &r0), mk_req(1_u32, &r1)];

    let (svc, calls) = make_counting_service(None);
    let mut retained = ClosedPopulations::new();
    let ans = svc
        .cross_file(
            CrossFileRun {
                requests: &reqs,
                bindings: &bindings,
                registered_work: Count::from(2_usize),
            },
            Handovers(Vec::new()),
            &mut retained,
        )
        .expect("coalesced cross_file succeeds");
    assert_eq!(calls.load(std::sync::atomic::Ordering::Acquire), 1_usize);
    assert_eq!(retained.entries.len(), 1_usize);
    assert!(ans.unread.is_empty());

    let (svc_ref, calls_ref) = make_counting_service(Some(
        ryo_relations::catalog::types::Relation::PackageDependency,
    ));
    let mut retained_ref = ClosedPopulations::new();
    let ans_ref = svc_ref
        .cross_file(
            CrossFileRun {
                requests: &reqs,
                bindings: &bindings,
                registered_work: Count::from(2_usize),
            },
            Handovers(Vec::new()),
            &mut retained_ref,
        )
        .expect("fallback cross_file succeeds");
    assert_eq!(
        calls_ref.load(std::sync::atomic::Ordering::Acquire),
        3_usize
    );
    assert_eq!(ans_ref.unread.len(), 1_usize);
    assert_eq!(ans_ref.unread[0].request, RequestPlace::from(1_u32));
}

/// A demanded ordered step whose scope is unsafe if its sole input is incomplete.
pub(super) fn ordered_plan() -> (PreparedProgram, PlanNodeId, PlanNodeId) {
    use ryo_operators::{
        LogicalNode, OperatorCall, OrderArguments, OrderComparison, OrderKind, PlanInput,
        PlanInputList, Prepare as _, SortDirection, prepare::service as preparing,
    };
    use ryo_symbols::intern::interface::InternServicePort as _;
    use ryo_table::table::{
        types::ShapeColumn,
        types::{CellKind, ColumnName},
    };
    let column = |name: &str| ColumnName::from(name.to_owned());
    let source = RelationInput::from(0_u32);
    let mut logical = preparing::logical_program();
    preparing::input(
        &mut logical,
        PlanInput::Relation(source),
        Shape::from(vec![
            ShapeColumn {
                name: column("group"),
                kind: CellKind::Node,
            },
            ShapeColumn {
                name: column("value"),
                kind: CellKind::Number,
            },
        ]),
    );
    let base = OperatorCall::Base(source);
    let input = preparing::node(
        &mut logical,
        LogicalNode {
            call: &base,
            inputs: PlanInputList(&[]),
            scope: StepScope::CrossFile,
        },
    );
    let order = OperatorCall::Order(OrderArguments {
        from: StepNumber::from(0_usize),
        keys: vec![column("group")],
        by: vec![OrderComparison {
            column: column("value"),
            kind: OrderKind::Number,
            direction: SortDirection::Ascending,
        }],
        position: column("position"),
        rank: column("rank"),
        step: column("step"),
    });
    let nodes = [PlanInput::Node(input)];
    let root = preparing::node(
        &mut logical,
        LogicalNode {
            call: &order,
            inputs: PlanInputList(&nodes),
            scope: StepScope::CrossFile,
        },
    );
    let mut words = ryo_symbols::factory::new(Off).layer(&FrozenDictionary::default());
    let plan = crate::scan::service_test::test_prepare()
        .prepare(&logical, &[], &mut words)
        .expect("valid ordered plan");
    (plan, input, root)
}

fn test_inputs<'a>(
    root: &'a RootPath,
    inventory: &'a [FilePath],
    scope: &'a ProjectSearchScope,
    given_inventory: &'a GivenProjectInventory,
    observe: &'a TestObs,
    root_check: ProjectRoot,
) -> ProjectInputs<'a, TestObs> {
    ProjectInputs {
        root,
        authority: ProjectAuthority::Given,
        root_check,
        inventory,
        scope,
        given_inventory,
        observe,
    }
}
