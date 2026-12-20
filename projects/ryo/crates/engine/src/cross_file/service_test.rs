//! Integration unit tests for `CrossFileService` across `project_population`, `receive`, and
//! `cross_file`.
use super::concepts::evaluate::types::EvaluationServices;
use super::concepts::joined::types::{BlockKey, FrontierSlotKey, JoinedHandovers};
use super::concepts::last_reader::interface::{
    HandoverRetentionServicePort, LastReaderServicePort,
};
use super::concepts::last_reader::types::{
    ReaderItem, ReaderTracker, ReaderUsage, RetainedHandle, RetainedSlot, WorkScope,
};
use super::concepts::population::interface::PopulationLayoutServicePort;
use super::concepts::population::types::{
    PopulationBuild, PopulationCatalog, PopulationParts, PopulationStaging, ProjectSourceParts,
};
use super::concepts::{
    carry, evaluate, framing, joined, last_reader, packing, population, project_collect,
    project_writing, readiness, repeats,
};
use super::interface::{
    CrossFileSessionServicePort as _, PopulationReachServicePort as _,
    ProjectSessionServicePort as _,
};
use super::types::{CrossFileAnswers, CrossFileWorkers, OwnedCutFrontier};
use crate::cross_file::types::ClosedPopulations;
use crate::missing::interface::MissingServicePort;
use crate::scan::service_test::{DummyWalkEngine, PanicOnPerFileProjectEngine};
use rustc_hash::FxHashMap;
use ryo_language::author::types::{
    DependencyFingerprint, EntryObservation, FilePath, GivenProjectInventory, ObservedEntries,
    ObservedEntryState, ProjectDependency, ProjectDependencyState, ProjectEntries,
    ProjectSearchScope, RootPath, SourcePath, ToolMessage,
};
use ryo_operators::prepare::concepts::logical_program::interface::LogicalProgramServicePort as _;
use ryo_operators::prepare::types::LogicalProgram;
use ryo_operators::worker_write::interface::WorkerWriteServicePort;
use ryo_plan::expansion::types::{EmitSubject, PlanEmit, RuleEmit};
use ryo_programs::load::types::ProgramParts;
use ryo_relations::catalog::interface::CatalogServicePort as _;
use ryo_table::pack_tables::interface::PackTablesServicePort;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;

use super::errors::CrossFileError;
use super::interface::CrossFileServicePort;
use super::types::{
    ClosedRule, CrossFileRequest, CrossFileRun, FinalizeState, Handovers, ProjectAuthority,
    ProjectInputs, ProjectReach, ProjectRoot, RequestFile, ShardCount, ShardOrdinal,
};
use crate::answers::types::{AbsentWord, RowKeeping};
use crate::rule_budget::interface::RuleBudgetServicePort;
use crate::rule_budget::types::BudgetCheck;
use crate::shard_spread::interface::{DispatchServicePort, ShardSpreadServicePort};
use crate::shard_spread::types::{CrossFileJobs, JobAnswers};
use crate::source_read::interface::SourceReadServicePort;
use crate::source_read::types::ProjectSource;

use crate::host_tables::interface::HostTablesServicePort as HostTables;
use crate::scan::types::{BindingPlace, RuleAnswer};
use crate::scan::types::{CarriedInput, CutFrontier};

use super::concepts::population::interface::{PopulationReadServicePort, PopulationServicePort};
use crate::completeness::types::CompletenessParts;
use crate::host_tables::types::HostValue;
use crate::scan::errors::FileRefusal;
use crate::scan::interface::{CarryWriterServicePort as _, CrossFileSinkServicePort};
use crate::scan::service_test::fake_store::Store;
use crate::scan::types::{
    BindingLayout, CarriedBlock, CarrySource, CarryTable, FileBytes, FileLanguage, RequestPlace,
    ScanBinding,
};
use instrumentation::Instruments;
use instrumentation::Off;
use population::types::RuleReachMap;
use population::types::SelectedProjectRelations;
use ryo_language::author::concepts::symbol_table::types::Symbols;
use ryo_language::connection::concepts::file_project::interface::FileProjectServicePort as FileProject;
use ryo_language::connection::concepts::language_port::errors::LanguageError;
use ryo_language::connection::concepts::language_port::interface::LanguagePortServicePort as LanguagePort;
use ryo_language::connection::concepts::language_port::types::ManifestReading;
use ryo_language::connection::concepts::language_port::types::ProjectAnswer;
use ryo_language::connection::concepts::language_port::types::ProjectToRead;
use ryo_language::connection::concepts::language_port::types::RefusedManifest;
use ryo_language::connection::concepts::project_rows::types::ProjectFileRows;
use ryo_language::connection::concepts::vocabulary::types::LinkedNames;
use ryo_language::connection::concepts::vocabulary::types::UnknownReasons;
use ryo_language::connection::types::LanguageConnection;
use ryo_operators::operands::types::OrderComparison;
use ryo_operators::operands::types::OrderKind;
use ryo_operators::operands::types::SortDirection;
use ryo_operators::operator_catalog::types::OperatorCall;
use ryo_operators::operator_catalog::types::OrderArguments;
use ryo_operators::prepare::interface::PrepareServicePort as _;
use ryo_operators::prepare::types::{
    ColumnSet, FrontierPlace, HostedNumber, InputNumber, LogicalNode, PlanInput, PlanInputList,
    PreparedProgram, RuleOrdinal, StepScope, SubjectScope,
};
use ryo_operators::steps::types::PlanNodeId;
use ryo_operators::steps::types::RelationInput;
use ryo_operators::steps::types::StepNumber;
use ryo_operators::worker_frame::interface::WorkerFrameServicePort as _;
use ryo_plan::lower::types::{BindingSlice, Plan, PlannedRule};
use ryo_plan::partition::types::{Crossing, CrossingBound, Cut, RuleCut, RuleSlice};
use ryo_programs::load::types::Admission;
use ryo_programs::load::types::AdmittedRule;
use ryo_programs::load::types::HostFiles;
use ryo_programs::load::types::HostSlicing;
use ryo_programs::load::types::InventoryNeed;
use ryo_programs::load::types::LayoutUse;
use ryo_programs::load::types::LoadEntry;
use ryo_programs::load::types::ProgramBase;
use ryo_programs::load::types::Programs;
use ryo_programs::load::types::RuleCoverage;
use ryo_relations::catalog::types::Relation;
use ryo_relations::cells::types::FileId;
use ryo_relations::description::types::{KindVocabularies, LanguageName, RelationName};
use ryo_symbols::intern::interface::InternServicePort;
use ryo_symbols::lookup::types::{FrozenDictionary, TextId};
use ryo_table::stored_read::interface::StoredReadServicePort as _;
use ryo_table::table::schema::{ColumnNumber, Shape};
use ryo_table::table::types::{CellKind, CellWord, ColumnName, Count, RowCount, ShapeColumn};
use ryo_table::table_write::interface::TableWriteServicePort as _;
use ryo_table::tables::interface::TablesServicePort as _;
use ryo_table::tables::types::WorkerShare;
use ryo_tree::tree_read::types::Presence;
use ryo_tree::trees::interface::TreesServicePort as _;
use std::collections::HashMap;
use std::iter::Empty;
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, PoisonError, RwLock};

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
    ) -> Result<impl Iterator<Item = impl ExactSizeIterator<Item = HostValue<'_>>>, FileRefusal>
    {
        Ok(std::iter::empty::<Empty<HostValue<'_>>>())
    }
}

struct TestLang;
impl LanguagePort for TestLang {
    type Instruments = Off;
    type Walk = DummyWalkEngine;
    type Project = PanicOnPerFileProjectEngine;
    fn connections(&self) -> &[LanguageConnection<Self::Walk, Self::Project>] {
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
        _: &mut ProjectFileRows,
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
            // Simulate an invalid receipt if the observer could not classify an entry.
            observed_entries: project
                .observed_entries
                .as_ref()
                .iter()
                .filter(|entry| entry.state != ObservedEntryState::Unknown)
                .cloned()
                .collect(),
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
impl MissingServicePort for TestMissing {
    fn missing_contribution(&self, _: &RootPath, path: &FilePath) -> ToolMessage {
        ToolMessage::from(format!("missing {}", path.as_ref()))
    }
}

struct TwoShardSpread;
struct Pair<'a, R>(&'a TwoShardSpread, R);
impl<'a, R> From<(&'a TwoShardSpread, R)> for Pair<'a, R> {
    fn from((spread, runner): (&'a TwoShardSpread, R)) -> Self {
        Self(spread, runner)
    }
}
impl ShardSpreadServicePort<TestStore> for TwoShardSpread {
    type Session<'a, R>
        = Pair<'a, R>
    where
        R: Fn(
                ShardOrdinal,
                ShardCount,
            ) -> Result<JobAnswers<<TestStore as Tables>::Answers>, CrossFileError>
            + Sync
            + 'a;
    fn width(&self) -> ShardCount {
        ShardCount::from(2_u32)
    }
}
impl<R> DispatchServicePort<TestStore> for Pair<'_, R>
where
    R: Fn(
            ShardOrdinal,
            ShardCount,
        ) -> Result<JobAnswers<<TestStore as Tables>::Answers>, CrossFileError>
        + Sync,
{
    fn spread(
        self,
        jobs: CrossFileJobs,
    ) -> Result<JobAnswers<<TestStore as Tables>::Answers>, CrossFileError> {
        assert_eq!(jobs.registered_work, Count::from(128_usize));
        let width = self.0.width();
        let mut all = (self.1)(ShardOrdinal::from(1_u32), width)?;
        all += (self.1)(ShardOrdinal::from(0_u32), width)?;
        Ok(all)
    }
}

struct RefusingBudget {
    calls: AtomicUsize,
}
impl RuleBudgetServicePort for RefusingBudget {
    fn check(&self) -> Result<BudgetCheck, ToolMessage> {
        if self.calls.fetch_add(1_usize, Ordering::Relaxed) == 1_usize {
            Ok(BudgetCheck::Exceeds)
        } else {
            Ok(BudgetCheck::Fits)
        }
    }
}

struct RecordingBuilder<T> {
    inner: T,
    builds: Arc<AtomicUsize>,
}

struct RecordingSession<'a, T, O>(&'a RecordingBuilder<T>, &'a O);
impl<'a, T, O> From<(&'a RecordingBuilder<T>, &'a O)> for RecordingSession<'a, T, O> {
    fn from((policy, observe): (&'a RecordingBuilder<T>, &'a O)) -> Self {
        Self(policy, observe)
    }
}
impl<T: PopulationServicePort, O: FileProject> PopulationReadServicePort
    for RecordingSession<'_, T, O>
{
    type Population = T::Population;

    fn build_project_population(
        self,
        programs: &Programs,
        selected: &[RuleOrdinal],
        inputs: &ProjectInputs<'_>,
    ) -> Self::Population {
        let _previous = self.0.builds.fetch_add(1, Ordering::Relaxed);
        T::Session::from((&self.0.inner, self.1))
            .build_project_population(programs, selected, inputs)
    }
}

struct RecordingLayout<L>(L);
impl<'a, T: PopulationServicePort, O: FileProject, S: Tables>
    From<(&'a RecordingBuilder<T>, (&'a O, &'a mut S))> for RecordingLayout<T::Layout<'a, O, S>>
{
    fn from((owner, state): (&'a RecordingBuilder<T>, (&'a O, &'a mut S))) -> Self {
        Self(T::Layout::from((&owner.inner, state)))
    }
}
impl<S: Tables, L: PopulationLayoutServicePort<S>> PopulationLayoutServicePort<S>
    for RecordingLayout<L>
{
    fn evaluate_relation_set(
        self,
        inputs: &ProjectInputs<'_>,
        rels: &[Relation],
        build: &mut PopulationBuild<S::Packed>,
    ) -> ProjectReach {
        self.0.evaluate_relation_set(inputs, rels, build)
    }
}
impl<T: PopulationServicePort> PopulationServicePort for RecordingBuilder<T> {
    type Layout<'a, O, S>
        = RecordingLayout<T::Layout<'a, O, S>>
    where
        Self: 'a,
        O: FileProject + 'a,
        S: Tables + 'a;
    type Sources = T::Sources;
    fn sources(&self) -> &Self::Sources {
        self.inner.sources()
    }
    type Packed = T::Packed;
    type Project = T::Project;
    type Population = T::Population;
    type Instruments = T::Instruments;
    fn instruments(&self) -> &Self::Instruments {
        self.inner.instruments()
    }

    type Session<'a, O>
        = RecordingSession<'a, T, O>
    where
        Self: 'a,
        O: FileProject + 'a;
    fn supports_in_visit(&self, inventory: &[FilePath], in_visit: &[Relation]) -> Presence {
        self.inner.supports_in_visit(inventory, in_visit)
    }

    fn snapshot_catalog(&self) -> PopulationCatalog {
        self.inner.snapshot_catalog()
    }

    fn selected_project_relations(
        &self,
        programs: &Programs,
        selected: &[RuleOrdinal],
    ) -> SelectedProjectRelations {
        self.inner.selected_project_relations(programs, selected)
    }

    fn finish_population(
        &self,
        inputs: &ProjectInputs<'_>,
        reach: RuleReachMap,
        build: PopulationStaging<Self::Packed>,
        catalog: PopulationCatalog,
    ) -> Self::Population {
        self.inner.finish_population(inputs, reach, build, catalog)
    }
}

struct TestObs(ProjectSearchScope, ObservedEntryState);
impl FileProject for TestObs {
    fn entry(&self, _: &Path) -> ObservedEntryState {
        self.1
    }
    fn entries(&self, paths: &[FilePath]) -> ObservedEntries {
        ObservedEntries::from(
            paths
                .iter()
                .map(|path| EntryObservation {
                    path: path.clone(),
                    state: self.1,
                })
                .collect::<Vec<_>>(),
        )
    }
    fn search_scope(&self) -> &ProjectSearchScope {
        &self.0
    }
}

impl SourceReadServicePort for TestObs {
    fn read_bytes(&self, _path: SourcePath<'_>) -> ProjectSource {
        ProjectSource::Unavailable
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

fn make_service<L>(
    language: L,
    spread: impl ShardSpreadServicePort<TestStore>,
    budget: impl RuleBudgetServicePort,
    builds: Arc<AtomicUsize>,
) -> impl CrossFileServicePort<Store = TestStore, Stores = TestStores, Instruments = Off>
where
    L: LanguagePort<Instruments = Off>,
{
    make_service_with_reader(language, spread, budget, builds, || {
        last_reader::factory::new(Off)
    })
}

fn make_service_with_reader<L, R>(
    language: L,
    spread: impl ShardSpreadServicePort<TestStore>,
    budget: impl RuleBudgetServicePort,
    builds: Arc<AtomicUsize>,
    make_reader: impl Fn() -> R,
) -> impl CrossFileServicePort<Store = TestStore, Stores = TestStores, Instruments = Off>
where
    L: LanguagePort<Instruments = Off>,
    R: LastReaderServicePort,
{
    let language = Arc::new(language);
    let stores = Arc::new(Store::default());
    let catalog = Arc::new(crate::scan::service_test::catalog(Off));
    let symbols = Arc::new(crate::scan::service_test::symbols(Off));
    let trees = crate::scan::service_test::trees(Off);
    let dictionaries = dictionaries(Off);
    let writers = project_writing::factory::new(
        Arc::clone(&catalog),
        Arc::clone(&symbols),
        dictionaries.clone(),
        Off,
    );
    let project_collect = project_collect::factory::new(
        Arc::clone(&language),
        TestMissing,
        Off,
        dictionaries.clone(),
        writers,
        catalog.form(),
    );
    let population = RecordingBuilder {
        builds,
        inner: population::factory::new(
            PopulationParts {
                description: ryo_relations::description::factory::new(Off),
                projector: catalog.form(),
                sources: ProjectSourceParts {
                    language,
                    stores: Arc::clone(&stores),
                    catalog: Arc::clone(&catalog),
                    symbols,
                    dictionaries: dictionaries.clone(),
                },
            },
            |parts, kit| {
                project_writing::factory::new(
                    Arc::clone(&parts.catalog),
                    Arc::clone(&parts.symbols),
                    parts.dictionaries.clone(),
                    kit,
                )
            },
            Off,
        ),
    };
    let operators = Arc::new(crate::scan::service_test::test_catalog());
    let framing = || {
        framing::factory::new(
            Arc::clone(&catalog),
            joined::factory::new(Arc::clone(&catalog), dictionaries.clone(), Off),
            readiness::factory::new(Arc::clone(&catalog), Arc::clone(&operators), Off),
            make_reader(),
            crate::scan::concepts::file_relations::factory::new(
                dictionaries.clone(),
                crate::scan::service_test::fake_store::table(Off),
                Off,
            ),
            Off,
        )
    };
    let evaluate = evaluate::factory::new(
        EvaluationServices {
            stores: Arc::clone(&stores),
            answers: crate::answers::factory::new(Off),
            framing: framing(),
            readiness: readiness::factory::new(Arc::clone(&catalog), Arc::clone(&operators), Off),
            repeats: repeats::factory::new(Arc::clone(&catalog), Off),
        },
        CompletenessParts {
            runner: crate::scan::service_test::worker,
            operators: Arc::clone(&operators),
            classifier: crate::completeness::factory::new(Off),
        },
        trees.locate(),
        budget,
        Off,
        dictionaries.clone(),
        trees,
    );
    super::factory::new(
        population,
        CrossFileWorkers {
            stores,
            carry: carry::factory::new(Off, dictionaries.clone(), packing::factory::new(Off)),
            project_collect,
            framing: framing(),
            evaluate,
            last_reader: make_reader(),
        },
        dictionaries,
        spread,
        Off,
    )
}

fn run<C>(
    service: &C,
    run: CrossFileRun<'_, TestHost, TestObs>,
    handed: Handovers<TestStore>,
    retained: &mut ClosedPopulations<<TestStore as PackTablesServicePort>::Packed>,
) -> Result<CrossFileAnswers<<TestStore as Tables>::Answers>, CrossFileError>
where
    C: CrossFileServicePort<Store = TestStore>,
{
    C::Session::from((service, run)).cross_file(handed, retained)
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
    Programs::from(ProgramParts {
        symbols: FrozenDictionary::default(),
        absent: TextId::from(0_u32),
        catalogs: vec![catalog],
        rules: entries,
    })
}

#[test]
fn cross_file_service_handles_refused_root_withheld_dependencies_spread_and_budget() {
    let populations = Arc::new(AtomicUsize::default());
    let svc = make_service(
        TestLang,
        crate::shard_spread::factory::new::<TestStore>(Off),
        crate::rule_budget::factory::new(Off),
        Arc::clone(&populations),
    );
    assert_eq!(populations.load(Ordering::Relaxed), 0_usize);
    check(&svc, &populations);
}
fn check<C>(svc: &C, populations: &AtomicUsize)
where
    C: CrossFileServicePort<Store = TestStore, Stores = TestStores, Instruments = Off>,
{
    let progs = make_programs(2_u32);
    let root = RootPath::from("/repo".to_owned());
    let scope = ProjectSearchScope::Undeclared;
    let given = GivenProjectInventory::default();
    let obs = TestObs(scope.clone(), ObservedEntryState::File);
    let inv = [FilePath::from("a.txt".to_owned())];
    let mk_inputs = |root_check| test_inputs(&root, &inv, &scope, &given, root_check);
    let pop = C::Project::from((svc, &obs)).project_population(
        &progs,
        &[RuleOrdinal::from(0_u32)],
        mk_inputs(ProjectRoot::Refused(ToolMessage::from(
            "root missing".to_owned(),
        ))),
    );
    assert_eq!(populations.load(Ordering::Relaxed), 1_usize);
    assert_eq!(
        pop.per_file(RuleOrdinal::from(0_u32)),
        ProjectReach::WholeProject
    );

    let mut handover = svc.handover(&FrozenDictionary::default(), AbsentWord::Missing, &[]);
    assert_eq!(Count::from(handover.records.len()), Count::from(0_usize));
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
        observe: &obs,
        rules: &rules,
        inventory_files: &inv_files,
        files: &[],
        hosted: &[],
    }];
    let mut retained = ClosedPopulations::default();
    let answers = run(
        svc,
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
    let sharded = make_service(
        TestLang,
        TwoShardSpread,
        RefusingBudget {
            calls: AtomicUsize::new(0_usize),
        },
        Arc::default(),
    );
    let b_ans = run(
        &sharded,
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
    calls: Arc<AtomicUsize>,
    refuse_relation: Option<Relation>,
}

impl LanguagePort for CountingLang {
    type Instruments = Off;
    type Walk = DummyWalkEngine;
    type Project = PanicOnPerFileProjectEngine;
    fn connections(&self) -> &[LanguageConnection<Self::Walk, Self::Project>] {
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
        _: &mut ProjectFileRows,
    ) -> Result<ProjectAnswer, LanguageError> {
        let _prev = self.calls.fetch_add(1_usize, Ordering::AcqRel);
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
            observed_entries: project.observed_entries.as_ref().to_vec(),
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
    Programs::from(ProgramParts {
        symbols: FrozenDictionary::default(),
        absent: TextId::from(0_u32),
        catalogs: vec![catalog],
        rules: entries,
    })
}

fn make_counting_service(
    refuse_relation: Option<Relation>,
) -> (
    impl CrossFileServicePort<Store = TestStore, Stores = TestStores, Instruments = Off>,
    Arc<AtomicUsize>,
) {
    let calls = Arc::new(AtomicUsize::new(0_usize));
    let svc = make_service(
        CountingLang {
            calls: Arc::clone(&calls),
            refuse_relation,
        },
        crate::shard_spread::factory::new::<TestStore>(Off),
        crate::rule_budget::factory::new(Off),
        Arc::default(),
    );
    (svc, calls)
}

#[test]
fn coalesced_closed_population_runs_once_and_falls_back_on_refusal() {
    let progs = make_programs_with_bases(&["file-package", "package-dependency"]);
    let root = RootPath::from("/repo".to_owned());
    let scope = ProjectSearchScope::Undeclared;
    let given = GivenProjectInventory::default();
    let obs = TestObs(scope.clone(), ObservedEntryState::File);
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
        },
        observe: &obs,
        rules,
        inventory_files: &inv_files,
        files: &[],
        hosted: &[],
    };
    let reqs = [mk_req(0_u32, &r0), mk_req(1_u32, &r1)];

    let (svc, calls) = make_counting_service(None);
    let mut retained = ClosedPopulations::default();
    let ans = run(
        &svc,
        CrossFileRun {
            requests: &reqs,
            bindings: &bindings,
            registered_work: Count::from(2_usize),
        },
        Handovers(Vec::new()),
        &mut retained,
    )
    .expect("coalesced cross_file succeeds");
    assert_eq!(calls.load(Ordering::Acquire), 1_usize);
    assert_eq!(retained.entries.len(), 1_usize);
    assert!(ans.unread.is_empty());

    let (svc_ref, calls_ref) = make_counting_service(Some(Relation::PackageDependency));
    let mut retained_ref = ClosedPopulations::default();
    let ans_ref = run(
        &svc_ref,
        CrossFileRun {
            requests: &reqs,
            bindings: &bindings,
            registered_work: Count::from(2_usize),
        },
        Handovers(Vec::new()),
        &mut retained_ref,
    )
    .expect("fallback cross_file succeeds");
    assert_eq!(calls_ref.load(Ordering::Acquire), 3_usize);
    assert_eq!(ans_ref.unread.len(), 1_usize);
    assert_eq!(ans_ref.unread[0].request, RequestPlace::from(1_u32));
}

/// A demanded ordered step whose scope is unsafe if its sole input is incomplete.
pub(super) fn ordered_plan() -> (PreparedProgram, PlanNodeId, PlanNodeId) {
    let column = |name: &str| ColumnName::from(name.to_owned());
    let source = RelationInput::from(0_u32);
    let operations = ryo_operators::prepare::concepts::logical_program::factory::new(Off);
    let mut logical = LogicalProgram::default();
    operations.input(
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
    let input = operations.node(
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
    let root = operations.node(
        &mut logical,
        LogicalNode {
            call: &order,
            inputs: PlanInputList(&nodes),
            scope: StepScope::CrossFile,
        },
    );
    let mut words = dictionaries(Off).layer(&FrozenDictionary::default());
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
    root_check: ProjectRoot,
) -> ProjectInputs<'a> {
    ProjectInputs {
        root,
        authority: ProjectAuthority::Given,
        root_check,
        inventory,
        scope,
        given_inventory,
    }
}

/// Install one observed history for the dictionary and its lookup service.
pub(crate) fn dictionaries<I>(kit: I) -> impl InternServicePort<Instruments = I>
where
    I: Instruments + Clone,
{
    let history = ryo_symbols::history::factory::new(kit.clone());
    let lookup = ryo_symbols::lookup::factory::new(kit.clone(), history);
    ryo_symbols::factory::new(kit, lookup)
}

#[test]
fn refusal_for_an_unknown_entry_does_not_poison_another_observers_request() {
    let svc = make_service(
        TestLang,
        crate::shard_spread::factory::new::<TestStore>(Off),
        crate::rule_budget::factory::new(Off),
        Arc::default(),
    );
    let programs = make_programs(1);
    let root = RootPath::from("/repo".to_owned());
    let inventory = [FilePath::from("a.txt".to_owned())];
    let scope = ProjectSearchScope::Undeclared;
    let unknown = TestObs(scope.clone(), ObservedEntryState::Unknown);
    let regular = TestObs(scope.clone(), ObservedEntryState::File);
    let given = GivenProjectInventory::default();
    let keys = [make_rule(0, 0)];
    let bindings = [make_binding(0)];
    let files = [RequestFile::Read {
        file: FileId::from(0_u32),
        path: SourcePath::from("a.txt"),
        bytes: FileBytes::from(&b"hi"[..]),
    }];
    let request = |id, observe| CrossFileRequest::<TestHost, TestObs> {
        programs: &programs,
        request: RequestPlace::from(id),
        inputs: test_inputs(&root, &inventory, &scope, &given, ProjectRoot::Usable),
        observe,
        rules: &keys,
        inventory_files: &files,
        files: &[],
        hosted: &[],
    };
    let reqs = [request(0_u32, &unknown), request(1_u32, &regular)];
    let answers = run(
        &svc,
        CrossFileRun {
            requests: &reqs,
            bindings: &bindings,
            registered_work: Count::from(2_usize),
        },
        Handovers(Vec::new()),
        &mut ClosedPopulations::default(),
    )
    .expect("run both requests");
    assert!(matches!(
        answers.rules[0].answer,
        RuleAnswer::Refused(FileRefusal::Project(_))
    ));
    assert_eq!(answers.dependencies.len(), 1);
    assert_eq!(answers.dependencies[0].request, RequestPlace::from(1_u32));
    assert_eq!(
        answers.dependencies[0].observed[0].state,
        ObservedEntryState::File
    );
}

/// Shared counters observed across an independent external [`LastReaderServicePort`] test double.
#[derive(Default)]
struct ExternalReaderCounters {
    count_calls: AtomicUsize,
    frontier_lookups: AtomicUsize,
    block_lookups: AtomicUsize,
    release_item_calls: AtomicUsize,
    released_frontiers: AtomicUsize,
    released_blocks: AtomicUsize,
    release_all_calls: AtomicUsize,
}

/// Independent external `LastReaderServicePort` implementation with zero delegation to `LastReaderService`.
struct ExternalLastReader {
    counters: Arc<ExternalReaderCounters>,
}

/// Independent concurrent retention store driven entirely by [`ExternalLastReader`].
struct ExternalRetention<S: Tables> {
    tracker: ReaderTracker,
    blocks: RwLock<FxHashMap<BlockKey, Arc<S::Packed>>>,
    frontiers: RwLock<FxHashMap<FrontierSlotKey, Arc<OwnedCutFrontier>>>,
    counters: Arc<ExternalReaderCounters>,
}

impl<'a, S>
    From<(
        &'a ExternalLastReader,
        ReaderTracker,
        FxHashMap<BlockKey, Arc<S::Packed>>,
        FxHashMap<FrontierSlotKey, Arc<OwnedCutFrontier>>,
    )> for ExternalRetention<S>
where
    S: Tables,
{
    fn from(
        (owner, tracker, blocks, frontiers): (
            &'a ExternalLastReader,
            ReaderTracker,
            FxHashMap<BlockKey, Arc<S::Packed>>,
            FxHashMap<FrontierSlotKey, Arc<OwnedCutFrontier>>,
        ),
    ) -> Self {
        Self {
            tracker,
            blocks: RwLock::new(blocks),
            frontiers: RwLock::new(frontiers),
            counters: Arc::clone(&owner.counters),
        }
    }
}

impl<S: Tables> HandoverRetentionServicePort<S> for ExternalRetention<S> {
    fn frontier(&self, key: FrontierSlotKey) -> RetainedSlot<OwnedCutFrontier> {
        let _prev = self
            .counters
            .frontier_lookups
            .fetch_add(1_usize, Ordering::Relaxed);
        let guard = self
            .frontiers
            .read()
            .unwrap_or_else(PoisonError::into_inner);
        guard.get(&key).map_or(RetainedSlot::Released, |entry| {
            RetainedSlot::Live(RetainedHandle(Arc::clone(entry)))
        })
    }

    fn block(&self, key: BlockKey) -> RetainedSlot<S::Packed> {
        let _prev = self
            .counters
            .block_lookups
            .fetch_add(1_usize, Ordering::Relaxed);
        let guard = self.blocks.read().unwrap_or_else(PoisonError::into_inner);
        guard.get(&key).map_or(RetainedSlot::Released, |entry| {
            RetainedSlot::Live(RetainedHandle(Arc::clone(entry)))
        })
    }

    fn release_after_reader(&self, work_index: Count) {
        let _prev = self
            .counters
            .release_item_calls
            .fetch_add(1_usize, Ordering::Relaxed);
        let Some(usage) = self.tracker.usage.get(usize::from(work_index)) else {
            return;
        };
        if usage.released.swap(true, Ordering::AcqRel) {
            return;
        }
        let mut dead_frontiers = Vec::new();
        for &slot in &usage.frontiers {
            if let Some(counter) = self.tracker.frontier_refs.get(&slot)
                && counter.fetch_sub(1_usize, Ordering::AcqRel) == 1_usize
            {
                dead_frontiers.push(slot);
            }
        }
        if !dead_frontiers.is_empty() {
            let mut guard = self
                .frontiers
                .write()
                .unwrap_or_else(PoisonError::into_inner);
            for slot in dead_frontiers {
                if guard.remove(&slot).is_some() {
                    let _prev_frontiers = self
                        .counters
                        .released_frontiers
                        .fetch_add(1_usize, Ordering::Relaxed);
                }
            }
        }
        let mut dead_blocks = Vec::new();
        for &block in &usage.blocks {
            if let Some(counter) = self.tracker.block_refs.get(&block)
                && counter.fetch_sub(1_usize, Ordering::AcqRel) == 1_usize
            {
                dead_blocks.push(block);
            }
        }
        if !dead_blocks.is_empty() {
            let mut guard = self.blocks.write().unwrap_or_else(PoisonError::into_inner);
            for block in dead_blocks {
                if guard.remove(&block).is_some() {
                    let _prev_live = self
                        .tracker
                        .live_blocks
                        .fetch_sub(1_usize, Ordering::AcqRel);
                    let _prev_blocks = self
                        .counters
                        .released_blocks
                        .fetch_add(1_usize, Ordering::Relaxed);
                }
            }
        }
    }

    fn release_all(&self) {
        let _prev = self
            .counters
            .release_all_calls
            .fetch_add(1_usize, Ordering::Relaxed);
        self.frontiers
            .write()
            .unwrap_or_else(PoisonError::into_inner)
            .clear();
        self.blocks
            .write()
            .unwrap_or_else(PoisonError::into_inner)
            .clear();
        self.tracker.live_blocks.store(0_usize, Ordering::Release);
    }
}

impl LastReaderServicePort for ExternalLastReader {
    type Retention<'a, S>
        = ExternalRetention<S>
    where
        Self: 'a,
        S: Tables + 'a;

    fn count_readers<S>(
        &self,
        items: &[ReaderItem<'_>],
        joined: &JoinedHandovers<S>,
    ) -> ReaderTracker
    where
        S: Tables,
    {
        let _prev = self
            .counters
            .count_calls
            .fetch_add(1_usize, Ordering::Relaxed);
        let mut lists: FxHashMap<&[FilePath], Count> = FxHashMap::default();
        let mut next_list = 0_usize;
        let mut tracker = ReaderTracker::default();
        for item in items {
            let inv_id = intern_external_slice(&mut lists, &mut next_list, item.inventory);
            let files_id = intern_external_slice(&mut lists, &mut next_list, item.files);
            let scope = WorkScope {
                binding: item.binding,
                inventory: inv_id,
                files: files_id,
            };
            tracker.scopes.push(scope);
            let repeats = tracker
                .scope_repeats
                .entry(scope)
                .or_insert(Count::from(0_usize));
            *repeats = Count::from(usize::from(*repeats).saturating_add(1_usize));
            let mut usage = ReaderUsage::default();
            for &file in item.frontier_files {
                let slot = FrontierSlotKey {
                    file,
                    binding: item.binding,
                    request: item.request,
                };
                let Some(frontier) = joined.frontiers.get(&slot) else {
                    continue;
                };
                usage.frontiers.push(slot);
                let fcount = tracker
                    .frontier_refs
                    .entry(slot)
                    .or_insert_with(|| AtomicUsize::new(0_usize));
                *fcount.get_mut() = (*fcount.get_mut()).saturating_add(1_usize);
                if let OwnedCutFrontier::Rows { inputs, .. } = frontier.as_ref() {
                    record_external_block_usage(file, inputs, joined, &mut usage, &mut tracker);
                }
            }
            tracker.usage.push(usage);
        }
        tracker
    }
}

fn make_service_with_external_reader<R>(
    make_reader: impl Fn() -> R,
) -> impl CrossFileServicePort<Store = TestStore, Stores = TestStores, Instruments = Off>
where
    R: LastReaderServicePort,
{
    make_service_with_reader(
        TestLang,
        crate::shard_spread::factory::new::<TestStore>(Off),
        crate::rule_budget::factory::new(Off),
        Arc::new(AtomicUsize::new(0_usize)),
        make_reader,
    )
}

fn record_external_block_usage<S>(
    file: FileId,
    inputs: &[CarriedInput],
    joined: &JoinedHandovers<S>,
    usage: &mut ReaderUsage,
    tracker: &mut ReaderTracker,
) where
    S: Tables,
{
    for &carried in inputs {
        let CarriedInput::Block(block_id) = carried else {
            continue;
        };
        let bkey = BlockKey {
            file,
            block: block_id,
        };
        if !joined.blocks.contains_key(&bkey) {
            continue;
        }
        usage.blocks.push(bkey);
        let bcount = tracker
            .block_refs
            .entry(bkey)
            .or_insert_with(|| AtomicUsize::new(0_usize));
        if *bcount.get_mut() == 0_usize {
            *tracker.live_blocks.get_mut() =
                (*tracker.live_blocks.get_mut()).saturating_add(1_usize);
        }
        *bcount.get_mut() = (*bcount.get_mut()).saturating_add(1_usize);
    }
}

fn intern_external_slice<'a>(
    lists: &mut FxHashMap<&'a [FilePath], Count>,
    next_list: &mut usize,
    slice: &'a [FilePath],
) -> Count {
    if let Some(&id) = lists.get(slice) {
        return id;
    }
    let id = Count::from(*next_list);
    *next_list = next_list.saturating_add(1_usize);
    let _prev = lists.insert(slice, id);
    id
}

fn make_split_crossing_catalog(ord: RuleOrdinal, step: StepNumber, shape: &Shape) -> Plan {
    let mut indices = HashMap::new();
    let _prev = indices.insert(ord, Count::from(0_usize));
    Plan {
        relations: Vec::new(),
        rules: vec![PlannedRule {
            rule: ord,
            steps: Vec::new(),
            emit: RuleEmit::Written(PlanEmit {
                step,
                subject: EmitSubject::from("file".to_owned()),
                key: Vec::new(),
                subject_column: ColumnNumber::from(0_u32),
            }),
            cut: RuleCut::Split(Cut {
                steps: vec![StepScope::PerFile, StepScope::CrossFile],
                crossing: vec![Crossing {
                    step: StepNumber::from(0_usize),
                    columns: ColumnSet(Box::new([
                        ColumnNumber::from(0_u32),
                        ColumnNumber::from(1_u32),
                    ])),
                    keys: Vec::new(),
                    bound: CrossingBound::All,
                    subject: SubjectScope::AllRows,
                    shape: shape.clone(),
                }],
                emit: StepScope::CrossFile,
            }),
            slice: RuleSlice::Unsliced,
            scopes: Vec::new(),
        }],
        unplanned: Vec::new(),
        indices,
    }
}

fn make_split_crossing_programs() -> (Programs, Shape) {
    let col = |name: &str| ColumnName::from(name.to_owned());
    let shape = Shape::from(vec![
        ShapeColumn {
            name: col("file"),
            kind: CellKind::File,
        },
        ShapeColumn {
            name: col("val"),
            kind: CellKind::Number,
        },
    ]);
    let mut logical = LogicalProgram::default();
    let operations = ryo_operators::prepare::concepts::logical_program::factory::new(Off);
    let ord = RuleOrdinal::from(0_u32);
    let frontier_in = PlanInput::Frontier(FrontierPlace {
        rule: ord,
        input: InputNumber::from(0_usize),
    });
    operations.input(&mut logical, frontier_in, shape.clone());
    let order = OperatorCall::Order(OrderArguments {
        from: StepNumber::from(0_usize),
        keys: vec![col("file")],
        by: vec![OrderComparison {
            column: col("val"),
            kind: OrderKind::Number,
            direction: SortDirection::Ascending,
        }],
        position: col("pos"),
        rank: col("rank"),
        step: col("step"),
    });
    let inputs = [frontier_in];
    let node = operations.node(
        &mut logical,
        LogicalNode {
            call: &order,
            inputs: PlanInputList(&inputs),
            scope: StepScope::CrossFile,
        },
    );
    let mut words = dictionaries(Off).layer(&FrozenDictionary::default());
    let plan = crate::scan::service_test::test_prepare()
        .prepare(&logical, &[], &mut words)
        .expect("order over frontier prepares");
    let step = StepNumber::from(usize::try_from(u32::from(node)).unwrap_or(0));
    let catalog = make_split_crossing_catalog(ord, step, &shape);
    let programs = Programs::from(ProgramParts {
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
        }],
    });
    (programs, shape)
}

fn carry_one_row_into_sink<X>(
    sink: &mut X,
    writes: impl WorkerWriteServicePort<Store = TestStore>,
    source: CarrySource<'_>,
    block_id: CarriedBlock,
    carried_table: &<TestStore as PackTablesServicePort>::Table,
    retained: &[ColumnNumber],
) where
    X: CrossFileSinkServicePort<TestStore, Off>,
{
    X::Writer::from((sink, writes))
        .carry(
            source,
            FileId::from(0_u32),
            [CarryTable {
                block: block_id,
                table: carried_table,
                retained,
            }],
        )
        .expect("carry 1-row block");
}

#[test]
fn external_last_reader_substitution_drives_cross_file_retention() {
    let counters = Arc::new(ExternalReaderCounters::default());
    let svc = make_service_with_external_reader(|| ExternalLastReader {
        counters: Arc::clone(&counters),
    });

    let (programs, shape) = make_split_crossing_programs();
    let root = RootPath::from("/repo".to_owned());
    let inventory = [FilePath::from("a.txt".to_owned())];
    let scope = ProjectSearchScope::Undeclared;
    let regular = TestObs(scope.clone(), ObservedEntryState::File);
    let given = GivenProjectInventory::default();
    let keys = [make_rule(0, 0)];
    let bindings = [make_binding(0)];
    let files = [RequestFile::Read {
        file: FileId::from(0_u32),
        path: SourcePath::from("a.txt"),
        bytes: FileBytes::from(&b"hi"[..]),
    }];

    // Carry a real 1-row block and cut frontier into a non-empty handover.
    let mut runner = crate::scan::service_test::workers::runner(
        TestStores::default().worker(WorkerShare(Count::from(1_usize))),
        Off,
    );
    let carried_table = {
        let mut table_writes = runner.writes();
        let prepared = table_writes.prepare(&shape);
        let mut row_sink = table_writes.write(&prepared, RowCount::from(1_usize));
        row_sink.row(&[CellWord::from(0_u64), CellWord::from(7_u64)]);
        row_sink.finish()
    };
    let mut handover = svc.handover(&FrozenDictionary::default(), AbsentWord::Missing, &[]);
    {
        let mut sink = svc.file(&mut handover);
        let carry_dict = dictionaries(Off).layer(&FrozenDictionary::default());
        let source = CarrySource {
            paths: &[SourcePath::from("a.txt")],
            symbols: &carry_dict,
            reserved: &[],
            absent: AbsentWord::Missing,
            language: FileLanguage::Unclaimed,
        };
        let block_id = CarriedBlock::from(0_u32);
        let retained = [ColumnNumber::from(0_u32), ColumnNumber::from(1_u32)];
        carry_one_row_into_sink(
            &mut sink,
            runner.writes(),
            source,
            block_id,
            &carried_table,
            &retained,
        );
        sink.frontier(
            FileId::from(0_u32),
            BindingPlace(Count::from(0_usize)),
            RequestPlace::from(0_u32),
            CutFrontier::Rows {
                inputs: &[CarriedInput::Block(block_id)],
                partial: &[],
            },
        );
    }
    svc.receive(&mut handover);

    let reqs = [CrossFileRequest::<TestHost, TestObs> {
        programs: &programs,
        request: RequestPlace::from(0_u32),
        inputs: test_inputs(&root, &inventory, &scope, &given, ProjectRoot::Usable),
        observe: &regular,
        rules: &keys,
        inventory_files: &files,
        files: &files,
        hosted: &[],
    }];
    let answers = run(
        &svc,
        CrossFileRun {
            requests: &reqs,
            bindings: &bindings,
            registered_work: Count::from(1_usize),
        },
        Handovers(vec![handover]),
        &mut ClosedPopulations::default(),
    )
    .expect("cross_file succeeds with independent external LastReaderServicePort");

    assert_eq!(answers.rules.len(), 1_usize);
    assert!(answers.unread.is_empty());
    let RuleAnswer::Rows { rows, .. } = &answers.rules[0].answer else {
        panic!(
            "expected 1-row answer from carried split frontier, got {:?}",
            answers.rules[0].answer
        );
    };
    assert_eq!(rows.rows(), RowCount::from(1_usize));
    assert_eq!(counters.count_calls.load(Ordering::Relaxed), 1_usize);
    // Readiness inspection + joined frontier materialization each read the live slot once.
    assert_eq!(counters.frontier_lookups.load(Ordering::Relaxed), 2_usize);
    assert_eq!(counters.block_lookups.load(Ordering::Relaxed), 1_usize);
    assert_eq!(counters.release_item_calls.load(Ordering::Relaxed), 1_usize);
    assert_eq!(counters.released_frontiers.load(Ordering::Relaxed), 1_usize);
    assert_eq!(counters.released_blocks.load(Ordering::Relaxed), 1_usize);
    assert_eq!(counters.release_all_calls.load(Ordering::Relaxed), 1_usize);
}
