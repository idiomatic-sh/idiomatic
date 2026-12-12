//! Integration unit tests for `CrossFileService` across `project_population`, `receive`, and
//! `cross_file`.

use super::concepts::budget::interface::RuleBudget;
use super::concepts::budget::service::UnboundedBudget;
use super::concepts::carry::types::Handover;
use super::concepts::missing::interface::MissingContribution;
use super::concepts::population::types::ClosedPopulations;
use super::concepts::spread::interface::CrossFileSpread;
use super::concepts::spread::service::SerialSpread;
use super::concepts::spread::types::{CrossFileJobs, JobAnswers};
use super::errors::CrossFileError;
use super::interface::CrossFile as _;
use super::service::{CrossFileEnv, CrossFileParts, CrossFileService};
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
use instrumentation::Off;
use ryo_language::{
    DependencyFingerprint, EntryObservation, FilePath, FileProject, GivenProjectInventory,
    LanguageConnection, LanguageError, LanguagePort, LinkedNames, ManifestReading, ObservedEntries,
    ObservedEntryState, ProjectAnswer, ProjectDependency, ProjectDependencyState, ProjectEntries,
    ProjectSearchScope, ProjectToRead, RefusedManifest, RootPath, SourcePath, SymbolTableService,
    Symbols, ToolMessage, UnknownReasons,
};
use ryo_operators::{
    CompareService, HostedNumber, KernelsService, OperatorCatalogService, PlanNodeId,
    PreparedProgram, RelationInput, RuleOrdinal, RunService, StepNumber, StepScope, StopsService,
};
use ryo_plan::{
    BindingSlice, Cut, EmitSubject, Plan, PlanEmit, PlannedRule, RuleCut, RuleEmit, RuleSlice,
};
use ryo_programs::{
    Admission, AdmittedRule, HostFiles, HostSlicing, InventoryNeed, LayoutUse, LoadEntry,
    ProgramBase, Programs, RuleCoverage,
};
use ryo_relations::{
    CatalogService, DescriptionService, FileId, KindVocabularies, LanguageName, RelationName,
    RowWriter,
};
use ryo_symbols::{Dictionary, FrozenDictionary, TextId};
use ryo_table::{ColumnNumber, Count, Shape, TableFill};
use ryo_tree::LocateService;
use std::collections::HashMap;
use std::marker::PhantomData;
use std::path::Path;

type TestStore = Store;
type TestStores = Store;

struct TestHost;
impl HostTables for TestHost {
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

struct TestLang;
impl LanguagePort for TestLang {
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
        _: &mut dyn RowWriter,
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

type TestRunService = RunService<KernelsService<CompareService<Off>, Off>, StopsService<Off>, Off>;

struct TwoShardSpread;
impl CrossFileSpread<TestStore> for TwoShardSpread {
    fn spread(
        &self,
        jobs: CrossFileJobs<'_, TestStore>,
    ) -> Result<JobAnswers<TestStore>, CrossFileError> {
        let mut all = JobAnswers::new();
        all.append(jobs.run_shard(ShardOrdinal::from(1_u32), ShardCount::from(2_u32))?);
        all.append(jobs.run_shard(ShardOrdinal::from(0_u32), ShardCount::from(2_u32))?);
        Ok(all)
    }
}

struct RefusingBudget;
impl RuleBudget for RefusingBudget {
    fn check(&self, rule: RuleOrdinal) -> Result<BudgetCheck, ToolMessage> {
        if rule == RuleOrdinal::from(0_u32) {
            Ok(BudgetCheck::Exceeds)
        } else {
            Ok(BudgetCheck::Fits)
        }
    }
}

struct TestEnv<Sp, B>(PhantomData<(Sp, B)>);
impl<Sp, B> CrossFileEnv for TestEnv<Sp, B>
where
    Sp: CrossFileSpread<TestStore>,
    B: RuleBudget,
{
    type Language = TestLang;
    type Stores = TestStores;
    type Host = TestHost;
    type Catalog = CatalogService;
    type Description = DescriptionService;
    type Operators = OperatorCatalogService<Off>;
    type Symbols = SymbolTableService;
    type Run = TestRunService;
    type Locate = LocateService<Off>;
    type Spread = Sp;
    type Budget = B;
    type Missing = TestMissing;
    type Instruments = Off;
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

fn make_service<Sp, B>(spread: Sp, budget: B) -> CrossFileService<TestEnv<Sp, B>>
where
    Sp: CrossFileSpread<TestStore>,
    B: RuleBudget,
{
    CrossFileService::new(CrossFileParts {
        language: TestLang,
        stores: Store::default(),
        catalog: CatalogService,
        description: DescriptionService,
        operators: OperatorCatalogService::new(Off),
        symbols: SymbolTableService,
        run: RunService::new(
            KernelsService::new(CompareService::new(Off), Off),
            StopsService::new(Off),
            Off,
        ),
        locate: LocateService::new(Off),
        spread,
        budget,
        missing: TestMissing,
        instruments: Off,
    })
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
    let svc = make_service(SerialSpread::new(Off), UnboundedBudget::new(Off));
    let progs = make_programs(2_u32);
    let root = RootPath::from("/repo".to_owned());
    let scope = ProjectSearchScope::Undeclared;
    let given = GivenProjectInventory::default();
    let obs = TestObs(scope.clone());
    let inv = [FilePath::from("a.txt".to_owned())];

    let mk_inputs = |root_check| ProjectInputs {
        root: &root,
        authority: ProjectAuthority::Given,
        root_check,
        inventory: &inv,
        scope: &scope,
        given_inventory: &given,
        observe: &obs,
    };
    let pop = svc.project_population(
        &progs,
        &[RuleOrdinal::from(0_u32)],
        mk_inputs(ProjectRoot::Refused(ToolMessage::from(
            "root missing".to_owned(),
        ))),
    );
    assert_eq!(
        pop.per_file(RuleOrdinal::from(0_u32)),
        ProjectReach::WholeProject
    );

    let mut handover =
        Handover::<TestStore>::new(&FrozenDictionary::default(), AbsentWord::Missing, &[]);
    {
        let mut sink = handover.file();
        sink.frontier(
            FileId::from(0_u32),
            BindingPlace(Count::from(0_usize)),
            RequestPlace::from(5_u32),
            CutFrontier::Rows {
                inputs: &[CarriedInput::Empty],
                partial: &[],
            },
        );
    }
    svc.receive(&mut handover);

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
    let sharded = make_service(TwoShardSpread, RefusingBudget);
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
