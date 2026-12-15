//! Replay and synthetic growth workloads for [`ryo_engine::CrossFileServicePort`].

use super::scan::carry_files_into_handovers;
use crate::corpus::{
    FixtureFile, ProjectionAnswers, check_all, check_ops, decode_capture, synthetic_file,
};
use crate::fake_store::Store;
use crate::programs::build_engine_programs;
use crate::screening::build_run_service;
use crate::walk::{EmptyHost, UNDECLARED_SCOPE};
use crate::workers::Workers;
use divan::Bencher;
use instrumentation::{Instruments, Off};
use ryo_engine::cross_file::interface::RuleBudgetServicePort;
use ryo_engine::selection::interface::SelectionServicePort as _;
use ryo_engine::{
    BindingLayout, BindingPlace, ClosedPopulations, ClosedRule, CrossFileAnswers, CrossFileEnv,
    CrossFileParts, CrossFileRequest, CrossFileRun, CrossFileServicePort, FileBytes, Handovers,
    MissingContribution, ProjectAuthority, ProjectInputs, ProjectReach, ProjectRoot, RequestFile,
    RequestPlace, RowKeeping, RuleAnswer, ScanBinding, SerialSpread,
};
use ryo_engine::{
    BuildPopulation as _, PopulationFactory as _, PopulationParts, ProjectPopulationFactory,
};
use ryo_language::{
    EntryObservation, FilePath, FileProject, GivenProjectInventory, LanguageConnection,
    LanguageError, LanguagePort, LinkedNames, ManifestReading, ObservedEntries, ObservedEntryState,
    ProjectAnswer, ProjectEntries, ProjectSearchScope, ProjectToRead, RootPath, SourcePath,
    SymbolTableService, Symbols, ToolMessage, UnknownReasons,
};
use ryo_operators::prefix::interface::PrefixServicePort;
use ryo_operators::{
    CompareService, KernelsService, OperatorCatalogService, RuleOrdinal, RunService, StopsService,
};
use ryo_plan::lower::types::BindingSlice;
use ryo_programs::Programs;
use ryo_relations::catalog::types::WorkspaceMemberRow;
use ryo_relations::{
    CatalogService, DescriptionService, cells::types::FileId, description::types::KindVocabularies,
    row_writer::interface::Rows,
};
use ryo_replay::{Capture, OperationId, OracleChecks, Preparation, ReplayCase, ReplayError};
use ryo_symbols::intern::interface::InternServicePort as Words;
use ryo_table::table::interface::TableServicePort;
use ryo_table::{
    stored_read::interface::StoredReadServicePort as _,
    table::{
        schema::ColumnNumber,
        types::{Count, RowNumber},
    },
};
use ryo_tree::trees::interface::TreesServicePort;
use std::hint::black_box;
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
        rows: &mut ryo_language::ProjectFileRows,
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

impl ryo_engine::CrossFileSource for BenchMissing {
    fn read_bytes(&self, _path: SourcePath<'_>) -> ryo_engine::ProjectSource {
        ryo_engine::ProjectSource::Unavailable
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
    type Populations = ProjectPopulationFactory<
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
    type Language = BenchLanguagePort<I>;
    type Stores = BenchStores;
    type Host = EmptyHost;
    type Catalog = CatalogService;
    type Description = DescriptionService;
    type Operators = OperatorCatalogService<Off>;
    type Symbols = SymbolTableService;
    type Projector = ryo_relations::form::service::FormService<
        ryo_relations::cells::service::RowEncoder<Self::Instruments>,
        ryo_relations::row_writer::service::RowWriterService<Self::Instruments>,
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
fn joined_rows(
    fixture: &crate::corpus::EngineFixture,
) -> Result<Vec<(String, [u64; 5])>, ReplayError> {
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

/// Check the selected builder against the captured reach before timing the coordinator.
fn check_population<O, T, Prefix, B>(
    dictionaries: O,
    programs: &Programs,
    inventory: &[FilePath],
    memberships: Vec<(u32, u32)>,
    whole: u64,
) -> Result<(), ReplayError>
where
    Prefix: PrefixServicePort + 'static,
    B: RuleBudgetServicePort,
    T: TreesServicePort,
    O: Words<Instruments = Off>,
{
    let builder =
        <BenchCrossFileEnv<Off, O, O, T, Prefix, B> as CrossFileEnv>::Populations::default()
            .create(PopulationParts {
                language: Arc::new(BenchLanguagePort::<Off>(memberships, PhantomData)),
                stores: Arc::new(Store::default()),
                catalog: Arc::new(CatalogService),
                description: DescriptionService,
                symbols: Arc::new(SymbolTableService),
                projector: ryo_relations::form::service::FormService::new(
                    ryo_relations::cells::service::RowEncoder::new(Off),
                    ryo_relations::row_writer::service::RowWriterService::new(Off),
                    Off,
                ),
                instruments: Off,
                dictionaries,
            });
    if builder.supports_in_visit(
        inventory,
        &[ryo_relations::catalog::types::Relation::WorkspaceMember],
    ) != ryo_tree::tree_read::types::Presence::Absent
    {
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

/// Builds a [`CrossFilePrepared`] harness from decoded corpus files, memberships, and kit.
fn build_cross_file_state<I, D, O, T, A, Prefix, B>(
    present: &str,
    files: Vec<FixtureFile>,
    memberships: Vec<(u32, u32)>,
    CrossFileWorkers { workers, budget }: CrossFileWorkers<I, D, O, T, A, Prefix, B>,
) -> CrossFilePrepared<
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
    let programs = build_engine_programs(present);
    let inv: Vec<_> = files
        .iter()
        .map(|file| FilePath::from(file.path.clone()))
        .collect();
    let svc =
        ryo_engine::factory::new(CrossFileParts::<BenchCrossFileEnv<I, D, O, T, Prefix, B>> {
            populations: ProjectPopulationFactory::default(),
            dictionaries: dictionaries.clone(),
            trees: trees.clone(),
            language: BenchLanguagePort(memberships, PhantomData),
            stores: Store::default(),
            catalog: CatalogService,
            description: DescriptionService,
            operators: OperatorCatalogService::new(ryo_operators::OperatorItems::all(), Off),
            symbols: SymbolTableService,
            run: build_run_service(unmeasured.clone(), prefix),
            locate: trees.locate(),
            spread: SerialSpread::new(kit.clone()),
            budget,
            missing: BenchMissing,
            projector: ryo_relations::form::service::FormService::new(
                ryo_relations::cells::service::RowEncoder::new(kit.clone()),
                ryo_relations::row_writer::service::RowWriterService::new(kit.clone()),
                kit.clone(),
            ),
            instruments: kit.clone(),
        })
        .cross_file();
    CrossFilePrepared {
        service: svc,
        programs,
        present_word: present.to_owned(),
        files,
        inventory: inv,
        kit: workers,
    }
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
    let mut handovers = carry_files_into_handovers(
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
    fn prepare(self, fixture: crate::corpus::EngineFixture) -> Result<Self::Prepared, ReplayError>;
    /// Run one recorded coordinator pass with the selected request count.
    fn run<const REQUESTS: usize>(state: &Self::Prepared)
    -> Result<CrossFileObserved, ReplayError>;
}

impl<F, I, D, O, T, A, Prefix, S> CrossFileSetup<I> for F
where
    F: FnOnce(
        crate::corpus::EngineFixture,
    ) -> Result<CrossFilePrepared<I, D, O, T, A, Prefix, S>, ReplayError>,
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
    fn prepare(self, fixture: crate::corpus::EngineFixture) -> Result<Self::Prepared, ReplayError> {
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
    move |fixture: crate::corpus::EngineFixture| {
        let prepared = build_cross_file_state(
            &fixture.present_word,
            fixture.files,
            fixture.memberships.clone(),
            kit,
        );
        check_population::<_, T, Prefix, B>(
            prepared.kit.unmeasured.clone(),
            &prepared.programs,
            &prepared.inventory,
            fixture.memberships,
            fixture.expected[15],
        )?;

        Ok(prepared)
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
        let fixture = decode_capture(capture)?;
        check_ops(capture, <Self as ReplayCase<I, Setup>>::OPERATION, 2)?;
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
        check_all(checks, &NAMES, &expected.counts, &actual.0);
        checks.check(
            "cross-file-joined-answers",
            verify_join::<REQUESTS>(&expected.rows, &actual.1),
        );
    }
}

/// Time the same worker scans, handover receipt and evaluation as the component replay.
pub(crate) fn receive_and_evaluate(bencher: Bencher<'_, '_>, count: u32) {
    let files: Vec<FixtureFile> = (0_u32..count)
        .map(|idx| synthetic_file(idx, "target"))
        .collect();
    let memberships: Vec<(u32, u32)> = (0_u32..count).map(|idx| (0_u32, idx)).collect();
    let state = build_cross_file_state("target", files, memberships, selected_workers(Off));
    bencher.bench_local(|| {
        let result = run_cross_file_pass::<_, _, _, _, _, _, _, 2>(&state);
        assert!(
            result.is_ok(),
            "cross-file sample failed: {:?}",
            result.as_ref().err()
        );
        let _observed = black_box(result);
    });
}
