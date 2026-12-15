//! Replay and synthetic growth workloads for [`ryo_engine::CrossFileServicePort`].
use super::scan;
use crate::corpus::{EngineFixture, FixtureFile, ProjectionAnswers};
use crate::fake_store::Store;
use crate::walk::{EmptyHost, UNDECLARED_SCOPE};
use crate::workers::Workers;
use crate::{corpus, programs, screening};
use divan::Bencher;
use instrumentation::{Instruments, Off};
use ryo_engine::completeness::types::CompletenessInputs;
use ryo_engine::cross_file::interface::RuleBudgetServicePort;
use ryo_engine::selection::interface::SelectionServicePort as _;
use ryo_engine::{
    BindingLayout, BindingPlace, ClosedPopulations, ClosedRule, CompletenessParts,
    CrossFileAnswers, CrossFileEnv, CrossFileParts, CrossFileRequest, CrossFileRun,
    CrossFileServicePort, CrossFileSource, FileBytes, Handovers, MissingContribution,
    PopulationParts, PopulationServicePort, ProjectAuthority, ProjectInputs, ProjectPopulation,
    ProjectReach, ProjectRoot, ProjectSource, ProjectSourceParts, RequestFile, RequestPlace,
    RowKeeping, RuleAnswer, ScanBinding, SerialSpread,
};
use ryo_language::{
    EntryObservation, FilePath, FileProject, GivenProjectInventory, LanguageConnection,
    LanguageError, LanguagePort, LinkedNames, ManifestReading, ObservedEntries, ObservedEntryState,
    ProjectAnswer, ProjectEntries, ProjectFileRows, ProjectSearchScope, ProjectToRead, RootPath,
    SourcePath, SymbolTableService, Symbols, ToolMessage, UnknownReasons,
};
use ryo_operators::completeness::interface::CompletenessServicePort;
use ryo_operators::completeness::types::AbsenceSensitivity;
use ryo_operators::prefix::interface::PrefixServicePort;
use ryo_operators::{
    CompareService, KernelsService, OperatorCatalog, OperatorCatalogService, OperatorItems,
    OperatorName, PlanNodeId, RuleOrdinal, RunService, StopsService,
};
use ryo_plan::lower::types::BindingSlice;
use ryo_programs::Programs;
use ryo_relations::catalog::types::{Relation, WorkspaceMemberRow};
use ryo_relations::cells::service::RowEncoder;
use ryo_relations::cells::types::FileId;
use ryo_relations::description::types::KindVocabularies;
use ryo_relations::form::interface::ProjectRows;
use ryo_relations::form::service::FormService;
use ryo_relations::row_writer::interface::Rows;
use ryo_relations::row_writer::service::RowWriterService;
use ryo_relations::{CatalogService, DescriptionService};
use ryo_replay::{Capture, OperationId, OracleChecks, Preparation, ReplayCase, ReplayError};
use ryo_symbols::intern::interface::InternServicePort as Words;
use ryo_table::stored_read::interface::StoredReadServicePort as _;
use ryo_table::table::interface::TableServicePort;
use ryo_table::table::schema::ColumnNumber;
use ryo_table::table::types::{Count, RowNumber};
use ryo_tree::tree_read::types::Presence;
use ryo_tree::trees::interface::TreesServicePort;
use std::hint;
use std::marker::PhantomData;
use std::path::Path;
use std::sync::Arc;

/// Worker store type used by cross-file benchmarks.
type BenchStore = Store;
/// Shared store factory type used by cross-file benchmarks.
type BenchStores = Store;
/// Concrete operator graph runner type used by cross-file benchmarks.
type BenchRunner<O, Prefix> =
    RunService<KernelsService<CompareService<Off>, Off, O>, StopsService<Off, Prefix>, Off>;

/// Corpus-backed [`LanguagePort`] emitting `WorkspaceMemberRow`s from manifest inventories.
struct BenchLanguagePort<I>(Vec<(u32, u32)>, PhantomData<I>);
impl<I: Instruments> LanguagePort for BenchLanguagePort<I> {
    type Instruments = I;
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
        rows: &mut ProjectFileRows,
    ) -> Result<ProjectAnswer, LanguageError> {
        let limit = u32::try_from(project.files.len()).unwrap_or(u32::MAX);
        for &(ws, member) in &self.0 {
            if ws < limit && member < limit {
                Rows::<WorkspaceMemberRow>::write(
                    rows,
                    WorkspaceMemberRow {
                        workspace: FileId::from(ws),
                        package: FileId::from(member),
                    },
                );
            }
        }
        Ok(ProjectAnswer {
            refused: Vec::new(),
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

/// [`MissingContribution`] and [`FileProject`] doubles for cross-file runs.
struct BenchMissing;
impl MissingContribution for BenchMissing {
    fn missing_contribution(&self, _: &RootPath, path: &FilePath) -> ToolMessage {
        ToolMessage::from(format!("missing {}", path.as_ref()))
    }
}
impl FileProject for BenchMissing {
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
        &UNDECLARED_SCOPE
    }
}

impl CrossFileSource for BenchMissing {
    fn read_bytes(&self, _path: SourcePath<'_>) -> ProjectSource {
        ProjectSource::Unavailable
    }
}

/// Production [`CrossFileEnv`] wired over measuring adapter `I`.
struct BenchCrossFileEnv<I, D, O, T, Prefix, B>(PhantomData<(I, D, O, T, Prefix, B)>);
impl<
    I,
    D: Words<Instruments = I>,
    O: Words<Instruments = Off>,
    T: TreesServicePort,
    Prefix: PrefixServicePort + 'static,
    B: RuleBudgetServicePort,
> CrossFileEnv for BenchCrossFileEnv<I, D, O, T, Prefix, B>
where
    I: Instruments + Clone,
{
    type Language = BenchLanguagePort<I>;
    type Stores = BenchStores;
    type Host = EmptyHost;
    type Catalog = CatalogService;
    type Operators = OperatorCatalogService<Off>;
    type Symbols = SymbolTableService;
    type Projector = FormService<
        RowEncoder<Self::Instruments>,
        RowWriterService<Self::Instruments>,
        Self::Instruments,
    >;
    type Run = BenchRunner<O, Prefix>;
    type Locate = T::Locate;
    type Spread = SerialSpread<I>;
    type Budget = B;
    type Missing = BenchMissing;
    type Instruments = I;
    type Dictionaries = D;
    type Trees = T;
}

/// Observed totals `(rules, joined_rows, dependencies, reach_whole)` from one [`CrossFileReplay`] run.
pub(crate) struct CrossFileObserved([u64; 4], CrossFileAnswers<BenchStore>);

/// `OnePerKey` keeps the lexicographically first token-link payload per member file.
fn joined_rows(fixture: &EngineFixture) -> Result<Vec<(String, [u64; 5])>, ReplayError> {
    let mut rows = Vec::new();
    for (index, file) in fixture.files.iter().enumerate() {
        let ordinal = u32::try_from(index).map_err(|err| ReplayError::new(err.to_string()))?;
        if fixture
            .memberships
            .iter()
            .any(|&(_, member)| member == ordinal)
            && let Some(&(start, end)) = file.links.iter().min()
        {
            // Published IDs index the answer dictionary, not the input file inventory.
            let id = u64::try_from(rows.len()).map_err(|err| ReplayError::new(err.to_string()))?;
            rows.push((
                file.path.clone(),
                [
                    (id << u32::BITS) | u64::from(start),
                    id,
                    (u64::from(start) << u32::BITS) | u64::from(end),
                    0,
                    0,
                ],
            ));
        }
    }
    Ok(rows)
}

/// Verify all original requests, including the result reused by repeat memoization.
fn verify_join<const REQUESTS: usize>(
    expected: &[(String, [u64; 5])],
    answers: &CrossFileAnswers<BenchStore>,
) -> Result<(), ReplayError> {
    if !answers.unread.is_empty()
        || answers.rules.len() != REQUESTS
        || answers.dependencies.len() != REQUESTS
    {
        return Err(ReplayError::new(
            "missing requests or unexpected unread files",
        ));
    }
    for ((answer, deps), ordinal) in answers.rules.iter().zip(&answers.dependencies).zip(0_u32..) {
        let request = RequestPlace::from(ordinal);
        if answer.request != request
            || answer.rule != RuleOrdinal::from(2)
            || !answer.skipped.is_empty()
            || !answer.partial.is_empty()
            || deps.request != request
            || !deps.consulted.is_empty()
            || !deps.observed.is_empty()
        {
            return Err(ReplayError::new(format!(
                "unexpected evidence for request {ordinal}"
            )));
        }
        let RuleAnswer::Rows {
            rows,
            partial,
            words,
        } = &answer.answer
        else {
            return Err(ReplayError::new(format!(
                "missing join for request {ordinal}"
            )));
        };
        let dictionary = words.read();
        if !partial.is_empty()
            || usize::from(rows.width()) != 5
            || usize::from(rows.rows()) != expected.len()
            || !expected.iter().zip(0_u32..).all(|((path,wanted), index)| {
                matches!(dictionary.path(rows.cell(RowNumber::from(index), ColumnNumber::from(1))),ryo_engine::AnswerWord::Known(text) if text.as_ref()==path) && *wanted
                    == [0_u32, 1, 2, 3, 4].map(|column| {
                        u64::from(rows.cell(RowNumber::from(index), ColumnNumber::from(column)))
                    })
            })
        {
            return Err(ReplayError::new(format!(
                "wrong joined payload for request {ordinal}"
            )));
        }
    }
    Ok(())
}

/// Identify the captured join step for the coordinator preflight and the classifier replay.
pub(super) fn closed_emit(
    programs: &Programs,
    operators: &impl OperatorCatalog,
) -> Result<OperatorName, ReplayError> {
    let rule = RuleOrdinal::from(2);
    let plan = ryo_programs::program_plan(programs, rule);
    let step = ryo_programs::program_emit(programs, rule).step;
    let index = u32::try_from(usize::from(step))
        .map_err(|error| ReplayError::new(format!("closed emit step overflow: {error}")))?;
    let call = ryo_operators::prepare::service::call(plan, PlanNodeId::from(index));
    let name = operators.name(call);
    if name == OperatorName::Select {
        Ok(name)
    } else {
        Err(ReplayError::new(
            "expected a two-source select in the closed rule",
        ))
    }
}

/// The fixture joins positive evidence. No missing input may turn it into a negative test.
fn check_completeness(
    policy: &impl CompletenessServicePort,
    name: OperatorName,
) -> Result<(), ReplayError> {
    if policy.sensitivity_of(name) != AbsenceSensitivity::Monotonic {
        return Err(ReplayError::new(
            "the closed join must use a monotonic two-source select",
        ));
    }
    Ok(())
}

/// Check the selected builder against the captured reach before timing the coordinator.
fn check_population<I, P, D>(
    builder: &impl PopulationServicePort<
        Instruments = I,
        Population = ProjectPopulation<BenchStores, I, SymbolTableService, P, D>,
    >,
    programs: &Programs,
    inventory: &[FilePath],
    whole: u64,
) -> Result<(), ReplayError>
where
    I: Instruments,
    P: ProjectRows + Clone + Send + Sync,
    D: Words<Instruments = I>,
{
    if builder.supports_in_visit(inventory, &[Relation::WorkspaceMember]) != Presence::Absent {
        return Err(ReplayError::new(
            "the corpus port has no per-file language connections",
        ));
    }
    let rule = RuleOrdinal::from(2);
    let population = builder.build_project_population(
        programs,
        &[rule],
        &ProjectInputs {
            root: &RootPath::from("/repo".to_owned()),
            authority: ProjectAuthority::Given,
            root_check: ProjectRoot::Usable,
            inventory,
            scope: &UNDECLARED_SCOPE,
            given_inventory: &GivenProjectInventory::default(),
            observe: &BenchMissing,
        },
    );
    if u64::from(population.per_file(rule) == ProjectReach::WholeProject) != whole {
        return Err(ReplayError::new(
            "project builder disagrees with the captured reach",
        ));
    }
    Ok(())
}

/// Inputs for cross-file replay, with the policy selected before timing begins.
struct CrossFileWorkers<I, D, O, T, A, Prefix, B> {
    /// Scan workers sharing the selected recorder.
    workers: Workers<I, D, O, T, A, Prefix>,
    /// Coordinator policy supplied before replay.
    budget: B,
}

/// Select the unbounded budget using the coordinator's recorder.
fn selected_workers<I>(
    kit: I,
) -> CrossFileWorkers<
    I,
    impl Words<Instruments = I>,
    impl Words<Instruments = Off>,
    impl TreesServicePort,
    impl TableServicePort + 'static,
    impl PrefixServicePort,
    impl RuleBudgetServicePort,
>
where
    I: Instruments,
{
    CrossFileWorkers {
        budget: ryo_engine::factory::new(kit.clone()).budget(),
        workers: crate::workers::bind(kit),
    }
}

/// Reusable corpus inputs. Each measured pass scans fresh worker handovers.
pub(crate) struct CrossFilePrepared<
    I,
    D: Words<Instruments = I>,
    O: Words<Instruments = Off>,
    T: TreesServicePort,
    A: TableServicePort + 'static,
    Prefix: PrefixServicePort + 'static,
    S,
> where
    I: Instruments + Clone,
{
    /// Coordinator receiving both workers.
    service: S,
    /// Compiled project rules shared by workers and coordinator.
    programs: Programs,
    /// Corpus word used to construct each scan.
    present_word: String,
    /// Source inputs for the workers.
    files: Vec<FixtureFile>,
    /// Project paths in original input order.
    inventory: Vec<FilePath>,
    /// Shared recording context for each fresh scan.
    kit: Workers<I, D, O, T, A, Prefix>,
}

/// A coordinator with its selected reach checked before the clock starts.
type VerifiedState<I, D, O, T, A, Prefix, S> =
    Result<CrossFilePrepared<I, D, O, T, A, Prefix, S>, ReplayError>;

/// Builds a [`CrossFilePrepared`] harness from decoded corpus files, memberships, and kit.
fn build_cross_file_state<I, D, O, T, A, Prefix, B>(
    present: &str,
    files: Vec<FixtureFile>,
    memberships: Vec<(u32, u32)>,
    whole: u64,
    CrossFileWorkers { workers, budget }: CrossFileWorkers<I, D, O, T, A, Prefix, B>,
) -> VerifiedState<
    I,
    D,
    O,
    T,
    A,
    Prefix,
    impl CrossFileServicePort<
        Store = BenchStore,
        Stores = BenchStores,
        Host = EmptyHost,
        Instruments = I,
    > + use<I, D, O, T, A, Prefix, B>,
>
where
    Prefix: PrefixServicePort + 'static,
    B: RuleBudgetServicePort,
    T: TreesServicePort,
    A: TableServicePort + 'static,
    D: Words<Instruments = I>,
    O: Words<Instruments = Off>,
    I: Instruments + Clone,
{
    let Workers {
        prefix,
        kit,
        dictionaries,
        unmeasured,
        trees,
        ..
    } = workers.clone();
    let programs = programs::build_engine_programs(present);
    let inv: Vec<_> = files
        .iter()
        .map(|file| FilePath::from(file.path.clone()))
        .collect();
    let svc = ryo_engine::factory::new({
        let sources = ProjectSourceParts {
            language: Arc::new(BenchLanguagePort(memberships, PhantomData)),
            stores: Arc::new(Store::default()),
            catalog: Arc::new(CatalogService),
            symbols: Arc::new(SymbolTableService),
            dictionaries: dictionaries.clone(),
            instruments: kit.clone(),
        };
        let population = ryo_engine::factory::new(PopulationParts {
            description: DescriptionService,
            projector: FormService::new(
                RowEncoder::new(kit.clone()),
                RowWriterService::new(kit.clone()),
                kit.clone(),
            ),
            sources,
        })
        .population();
        check_population(&population, &programs, &inv, whole)?;
        let classifier = ryo_engine::factory::new(CompletenessInputs {
            instruments: kit.clone(),
        })
        .completeness();
        let operators = OperatorCatalogService::new(OperatorItems::all(), Off);
        check_completeness(&classifier, closed_emit(&programs, &operators)?)?;
        CrossFileParts::<BenchCrossFileEnv<I, D, O, T, Prefix, B>, _, _> {
            population,
            trees: trees.clone(),
            completeness: CompletenessParts {
                runner: screening::build_run_service(unmeasured.clone(), prefix),
                operators,
                classifier,
            },
            locate: trees.locate(),
            spread: SerialSpread::new(kit.clone()),
            budget,
            missing: BenchMissing,
        }
    })
    .cross_file();
    Ok(CrossFilePrepared {
        service: svc,
        programs,
        present_word: present.to_owned(),
        files,
        inventory: inv,
        kit: workers,
    })
}

/// Populate the project, scan the files, receive both workers and evaluate the requests.
fn run_cross_file_pass<I, D, O, T, A, Prefix, S, const REQUESTS: usize>(
    state: &CrossFilePrepared<I, D, O, T, A, Prefix, S>,
) -> Result<CrossFileObserved, ReplayError>
where
    Prefix: PrefixServicePort + 'static,
    S: CrossFileServicePort<
            Store = BenchStore,
            Stores = BenchStores,
            Host = EmptyHost,
            Instruments = I,
        >,
    T: TreesServicePort,
    A: TableServicePort + 'static,
    D: Words<Instruments = I>,
    O: Words<Instruments = Off>,
    I: Instruments + Clone,
{
    let (root, given, observe) = (
        RootPath::from("/repo".to_owned()),
        GivenProjectInventory::default(),
        BenchMissing,
    );
    let mk_in = || ProjectInputs {
        root: &root,
        authority: ProjectAuthority::Given,
        root_check: ProjectRoot::Usable,
        inventory: &state.inventory,
        scope: &UNDECLARED_SCOPE,
        given_inventory: &given,
        observe: &observe,
    };
    // Match the query pipeline's execute_single_slot. It plans project reach before
    // running scan shards, then evaluates the received handovers. Population is also
    // the registered first production entry. Keep fresh scans inside this shared pass
    // so replay and Divan both time them and the corpus checks observe their points.
    let pop = state
        .service
        .project_population(&state.programs, &[RuleOrdinal::from(2)], mk_in());
    let reach = u64::from(pop.per_file(RuleOrdinal::from(2)) == ProjectReach::WholeProject);
    let mut handovers = scan::carry_files_into_handovers(
        state.kit.clone(),
        &state.present_word,
        &state.files,
        &state.programs,
        &state.service,
    )?;
    for handover in &mut handovers {
        state.service.receive(handover);
    }
    let bindings = [ScanBinding {
        load: Count::from(0),
        rule: RuleOrdinal::from(2),
        slice: BindingSlice::Ordinary,
        hosted: Box::new([]),
        layout: BindingLayout::NoneNeeded,
        given: Box::new([]),
    }];
    let closed = [ClosedRule {
        binding: BindingPlace(Count::from(0)),
        rule: RuleOrdinal::from(2),
        rows: RowKeeping::OnePerKey,
    }];
    let req_files: Vec<_> = state
        .files
        .iter()
        .enumerate()
        .map(|(idx, file)| RequestFile::Read {
            file: FileId::from(u32::try_from(idx).unwrap_or(u32::MAX)),
            path: SourcePath::from(file.path.as_str()),
            bytes: FileBytes::from(file.source.as_slice()),
        })
        .collect();
    let mk_req = |req_id: u32| CrossFileRequest::<EmptyHost, BenchMissing> {
        programs: &state.programs,
        request: RequestPlace::from(req_id),
        inputs: mk_in(),
        rules: &closed,
        inventory_files: &req_files,
        files: &req_files,
        hosted: &[],
    };
    let (requests, mut retained) = (
        std::array::from_fn::<_, REQUESTS, _>(|index| {
            mk_req(u32::try_from(index).unwrap_or(u32::MAX))
        }),
        ClosedPopulations::new(),
    );
    let run = CrossFileRun {
        requests: &requests,
        bindings: &bindings,
        registered_work: Count::from(REQUESTS),
    };
    let answers = state
        .service
        .cross_file(run, Handovers(handovers), &mut retained)
        .map_err(|error| ReplayError::new(format!("cross-file evaluation failed: {error}")))?;
    let joined: u64 = answers
        .rules
        .iter()
        .map(|entry| match &entry.answer {
            RuleAnswer::Rows { rows, .. } => u64::try_from(usize::from(rows.rows())).unwrap_or(0),
            RuleAnswer::Empty { .. } | RuleAnswer::Refused(_) | RuleAnswer::SyntaxRejected => 0,
        })
        .sum();
    Ok(CrossFileObserved(
        [
            u64::try_from(answers.rules.len()).unwrap_or(u64::MAX),
            joined,
            u64::try_from(answers.dependencies.len()).unwrap_or(u64::MAX),
            reach,
        ],
        answers,
    ))
}

/// Bind an opaque coordinator to the replay's worker types before timing.
pub(crate) trait CrossFileSetup<I> {
    /// Decoded corpus state shared with the verification pass.
    type Prepared;
    /// Prepare the selected coordinator and check the expected population reach.
    fn prepare(self, fixture: EngineFixture) -> Result<Self::Prepared, ReplayError>;
    /// Run one recorded coordinator pass with the selected request count.
    fn run<const REQUESTS: usize>(state: &Self::Prepared)
    -> Result<CrossFileObserved, ReplayError>;
}

impl<F, I, D, O, T, A, Prefix, S> CrossFileSetup<I> for F
where
    F: FnOnce(EngineFixture) -> Result<CrossFilePrepared<I, D, O, T, A, Prefix, S>, ReplayError>,
    I: Instruments,
    D: Words<Instruments = I>,
    O: Words<Instruments = Off>,
    T: TreesServicePort,
    A: TableServicePort + 'static,
    Prefix: PrefixServicePort + 'static,
    S: CrossFileServicePort<
            Store = BenchStore,
            Stores = BenchStores,
            Host = EmptyHost,
            Instruments = I,
        >,
{
    type Prepared = CrossFilePrepared<I, D, O, T, A, Prefix, S>;
    fn prepare(self, fixture: EngineFixture) -> Result<Self::Prepared, ReplayError> {
        self(fixture)
    }
    fn run<const REQUESTS: usize>(
        state: &Self::Prepared,
    ) -> Result<CrossFileObserved, ReplayError> {
        run_cross_file_pass::<_, _, _, _, _, _, _, REQUESTS>(state)
    }
}

/// Bind the budget and workers to the same recorder.
pub(crate) fn cross_file_workers<I>(kit: I) -> impl CrossFileSetup<I> + 'static
where
    I: Instruments,
{
    bind_workers(selected_workers(kit))
}
/// Pair the decoded fixture with the selected coordinator and verify project reach.
fn bind_workers<I, D, O, T, A, Prefix, B>(
    kit: CrossFileWorkers<I, D, O, T, A, Prefix, B>,
) -> impl CrossFileSetup<I> + 'static
where
    I: Instruments,
    D: Words<Instruments = I>,
    O: Words<Instruments = Off>,
    T: TreesServicePort,
    A: TableServicePort + 'static,
    Prefix: PrefixServicePort + 'static,
    B: RuleBudgetServicePort + 'static,
{
    move |fixture: EngineFixture| {
        build_cross_file_state(
            &fixture.present_word,
            fixture.files,
            fixture.memberships,
            fixture.expected[15],
            kit,
        )
    }
}

/// Replay `CrossFileServicePort` (`project_population`, `receive`, `cross_file`) across the four corpora.
pub(crate) struct CrossFileReplay<const REQUESTS: usize = 2>;
impl<I, Setup, const REQUESTS: usize> ReplayCase<I, Setup> for CrossFileReplay<REQUESTS>
where
    I: Instruments,
    Setup: CrossFileSetup<I>,
{
    const OPERATION: OperationId = OperationId::new("engine.cross_file.receive_and_evaluate");
    type Prepared = Setup::Prepared;
    type Expected = ProjectionAnswers<[u64; 5], 4>;
    type Output<'a>
        = Result<CrossFileObserved, ReplayError>
    where
        Self::Prepared: 'a;
    fn prepare(
        capture: &Capture,
        kit: Setup,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let fixture = corpus::decode_capture(capture)?;
        corpus::check_ops(capture, <Self as ReplayCase<I, Setup>>::OPERATION, 2)?;
        let exp = fixture.expected;
        let rows = joined_rows(&fixture)?;
        let prepared = kit.prepare(fixture)?;
        Ok(Preparation {
            prepared,
            expected: ProjectionAnswers {
                counts: if REQUESTS == 1 {
                    [
                        1,
                        u64::try_from(rows.len())
                            .map_err(|err| ReplayError::new(err.to_string()))?,
                        1,
                        exp[15],
                    ]
                } else {
                    [exp[12], exp[13], exp[14], exp[15]]
                },
                rows,
            },
        })
    }
    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        Setup::run::<REQUESTS>(state)
    }
    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        const NAMES: [&str; 4] = [
            "cross-file-rules",
            "cross-file-joined-rows",
            "cross-file-dependencies",
            "cross-file-reach-whole",
        ];
        let actual = match actual {
            Ok(observation) => observation,
            Err(error) => {
                checks.check("cross-file-joined-answers", Err(error));
                return;
            }
        };
        corpus::check_all(checks, &NAMES, &expected.counts, &actual.0);
        checks.check(
            "cross-file-joined-answers",
            verify_join::<REQUESTS>(&expected.rows, &actual.1),
        );
    }
}

/// Time the same worker scans, handover receipt and evaluation as the component replay.
pub(crate) fn receive_and_evaluate(bencher: Bencher<'_, '_>, count: u32) {
    let files: Vec<FixtureFile> = (0_u32..count)
        .map(|idx| corpus::synthetic_file(idx, "target"))
        .collect();
    let memberships: Vec<(u32, u32)> = (0_u32..count).map(|idx| (0_u32, idx)).collect();
    let state = build_cross_file_state("target", files, memberships, 1_u64, selected_workers(Off));
    assert!(
        state.is_ok(),
        "synthetic project setup failed: {:?}",
        state.as_ref().err()
    );
    if let Ok(state) = state {
        bencher.bench_local(|| {
            let result = run_cross_file_pass::<_, _, _, _, _, _, _, 2>(&state);
            assert!(
                result.is_ok(),
                "cross-file sample failed: {:?}",
                result.as_ref().err()
            );
            let _observed = hint::black_box(result);
        });
    }
}
