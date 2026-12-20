//! Replay and synthetic growth workloads for [`ryo_engine::cross_file::interface::CrossFileServicePort`].
use super::scan;
use crate::corpus::{EngineFixture, FixtureFile, ProjectionAnswers};
use crate::fake_store::Store;
use crate::population::{self as bench_population, BenchLanguagePort};
use crate::walk::{EmptyHost, UNDECLARED_SCOPE};
use crate::workers::{self, BenchMissing, Workers};
use crate::{corpus, programs};
use divan::Bencher;
use instrumentation::{Instruments, Off, recording::Recorder};
use rustc_hash::FxHashMap;
use ryo_engine::answers::interface::AnswersServicePort as _;
use ryo_engine::answers::types::{AnswerWord, RowKeeping};
use ryo_engine::completeness::interface::CompletenessServicePort as EngineCompleteness;
use ryo_engine::cross_file::concepts::carry::{
    interface::{CarryServicePort, JoinServicePort as _},
    types::SeedPrefix,
};
use ryo_engine::cross_file::concepts::evaluate::interface::EvaluateServicePort;
use ryo_engine::cross_file::concepts::framing::interface::FramingServicePort;
use ryo_engine::cross_file::concepts::framing::types::CarriedNodeSet;
use ryo_engine::cross_file::concepts::joined::types::{FrontierSlotKey, JoinedHandovers};
use ryo_engine::cross_file::concepts::last_reader::{
    interface::{HandoverRetentionServicePort, LastReaderServicePort},
    types::{ReaderTracker, RetainedSlot},
};
use ryo_engine::cross_file::concepts::population::interface::{
    PopulationReadServicePort as _, PopulationServicePort,
};
use ryo_engine::cross_file::concepts::readiness::interface::ReadinessServicePort as _;
use ryo_engine::cross_file::concepts::repeats::interface::RepeatsServicePort;
use ryo_engine::cross_file::concepts::{
    carry, joined, last_reader, packing, project_collect, project_writing,
};
use ryo_engine::cross_file::interface::{
    CrossFileServicePort, CrossFileSessionServicePort, PopulationReachServicePort as _,
    ProjectSessionServicePort as _,
};
use ryo_engine::cross_file::types::{
    ClosedPopulations, ClosedRule, CrossFileAnswers, CrossFileRequest, CrossFileRun,
    CrossFileWorkers, Handovers, OwnedCutFrontier, ProjectAuthority, ProjectInputs, ProjectReach,
    ProjectRoot, RequestFile,
};
use ryo_engine::rule_budget::types::BudgetCheck;
use ryo_engine::scan::types::{
    BindingLayout, BindingPlace, FileBytes, RequestPlace, RuleAnswer, ScanBinding,
};
use ryo_language::author::types::{FilePath, GivenProjectInventory, RootPath, SourcePath};
use ryo_operators::{
    completeness::{interface::CompletenessServicePort, types::AbsenceSensitivity},
    operator_catalog::{
        interface::OperatorCatalogServicePort as OperatorCatalog, types::OperatorName,
    },
    prefix::interface::PrefixServicePort,
    prepare::types::{PreparedNode, PreparedProgram, RuleOrdinal},
    steps::types::PlanNodeId,
};
use ryo_plan::lower::types::BindingSlice;
use ryo_programs::load::types::{ProgramEmitView, ProgramPlanView, Programs};
use ryo_relations::{
    catalog::{interface::CatalogServicePort, types::Relation},
    cells::types::FileId,
};
use ryo_replay::{Capture, OperationId, OracleChecks, Preparation, ReplayCase, ReplayError};
use ryo_symbols::intern::interface::InternServicePort as Words;
use ryo_symbols::lookup::types::{FrozenDictionary, TextCount};
use ryo_table::{
    stored_read::interface::StoredReadServicePort as _,
    table::{
        interface::TableServicePort,
        schema::ColumnNumber,
        types::{Count, RowNumber},
    },
    tables::{interface::TablesServicePort as _, types::WorkerShare},
    worker_tables::interface::WorkerTablesServicePort as Tables,
};
use ryo_tree::{
    tree_lookup::interface::TreeLookupServicePort as _, tree_read::types::Presence,
    trees::interface::TreesServicePort,
};
use std::{hint, marker::PhantomData, sync::Arc};

/// Worker store type used by cross-file benchmarks.
type BenchStore = Store;
/// Shared store factory type used by cross-file benchmarks.
type BenchStores = Store;

/// Observed totals `(rules, joined_rows, dependencies, reach_whole)` from one [`CrossFileReplay`] run.
pub(crate) struct CrossFileObserved([u64; 4], CrossFileAnswers<<BenchStore as Tables>::Answers>);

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
    answers: &CrossFileAnswers<<BenchStore as Tables>::Answers>,
) -> Result<(), ReplayError> {
    if !answers.unread.is_empty()
        || answers.rules.len() != REQUESTS
        || answers.dependencies.len() != REQUESTS
    {
        return Err(ReplayError::new("missing requests or unread files"));
    }
    for ((answer, deps), ordinal) in answers.rules.iter().zip(&answers.dependencies).zip(0_u32..) {
        let req = RequestPlace::from(ordinal);
        if answer.request != req
            || answer.rule != RuleOrdinal::from(2)
            || !answer.skipped.is_empty()
            || !answer.partial.is_empty()
            || deps.request != req
            || !deps.consulted.is_empty()
            || !deps.observed.is_empty()
        {
            return Err(ReplayError::new(format!("unexpected evidence {ordinal}")));
        }
        let RuleAnswer::Rows {
            rows,
            partial,
            words,
        } = &answer.answer
        else {
            return Err(ReplayError::new(format!("missing join {ordinal}")));
        };
        let decoder = ryo_engine::answers::factory::new(Off);
        let dictionary = decoder.read(words);
        if !partial.is_empty()
            || usize::from(rows.width()) != 5
            || usize::from(rows.rows()) != expected.len()
            || !expected.iter().zip(0_u32..).all(|((path,wanted), index)| {
                matches!(decoder.path(&dictionary,rows.cell(RowNumber::from(index), ColumnNumber::from(1))),AnswerWord::Known(text) if text.as_ref()==path) && *wanted
                    == [0_u32, 1, 2, 3, 4].map(|column| {
                        u64::from(rows.cell(RowNumber::from(index), ColumnNumber::from(column)))
                    })
            })
        {
            return Err(ReplayError::new(format!("wrong joined payload {ordinal}")));
        }
    }
    Ok(())
}

/// Resolves the compiled plan and emit node identifier for `rule`.
fn rule_emit_node(
    programs: &Programs,
    rule: RuleOrdinal,
) -> Result<(&PreparedProgram, PlanNodeId), ReplayError> {
    let plan = ProgramPlanView::from((programs, rule))
        .0
        .map_err(|error| ReplayError::new(error.to_string()))?;
    let step = ProgramEmitView::from((programs, rule))
        .0
        .map_err(|error| ReplayError::new(error.to_string()))?
        .step;
    let index = u32::try_from(usize::from(step))
        .map_err(|error| ReplayError::new(format!("emit step overflow: {error}")))?;
    Ok((plan, PlanNodeId::from(index)))
}

/// Identify the captured join step for the coordinator preflight and the classifier replay.
pub(super) fn closed_emit(
    programs: &Programs,
    operators: &impl OperatorCatalog,
) -> Result<OperatorName, ReplayError> {
    let (plan, emit_node) = rule_emit_node(programs, RuleOrdinal::from(2))?;
    let name = operators.name(PreparedNode::from((plan, emit_node)).call);
    (name == OperatorName::Select)
        .then_some(name)
        .ok_or_else(|| ReplayError::new("expected a two-source select in the closed rule"))
}

/// The fixture joins positive evidence. No missing input may turn it into a negative test.
fn check_completeness(
    policy: &impl CompletenessServicePort,
    name: OperatorName,
) -> Result<(), ReplayError> {
    (policy.sensitivity_of(name) == AbsenceSensitivity::Monotonic)
        .then_some(())
        .ok_or_else(|| ReplayError::new("closed join must use a monotonic two-source select"))
}

/// Check the selected builder against the captured reach before timing the coordinator.
fn check_population<P>(
    builder: &P,
    programs: &Programs,
    inventory: &[FilePath],
    whole: u64,
) -> Result<(), ReplayError>
where
    P: PopulationServicePort,
{
    if builder.supports_in_visit(inventory, &[Relation::WorkspaceMember]) != Presence::Absent {
        return Err(ReplayError::new(
            "no per-file language connections expected",
        ));
    }
    let rule = RuleOrdinal::from(2);
    let inputs = ProjectInputs {
        root: &RootPath::from("/repo".to_owned()),
        authority: ProjectAuthority::Given,
        root_check: ProjectRoot::Usable,
        inventory,
        scope: &UNDECLARED_SCOPE,
        given_inventory: &GivenProjectInventory::default(),
    };
    let population = P::Session::from((builder, &BenchMissing)).build_project_population(
        programs,
        &[rule],
        &inputs,
    );
    (u64::from(population.per_file(rule) == ProjectReach::WholeProject) == whole)
        .then_some(())
        .ok_or_else(|| ReplayError::new("project builder disagrees with the captured reach"))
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

/// Verifies completeness classification and joined-phase contracts before coordinator construction.
fn check_bench_contracts<I, D, O, T, A, Prefix, Cat, Op, Cls>(
    workers: &Workers<I, D, O, T, A, Prefix>,
    catalog: &Arc<Cat>,
    operators: &Arc<Op>,
    programs: &Programs,
    sample_path: Option<&FilePath>,
    classifier: &Cls,
) -> Result<(), ReplayError>
where
    I: Instruments + Clone,
    D: Words<Instruments = I>,
    O: Words<Instruments = Off>,
    T: TreesServicePort,
    A: TableServicePort + 'static,
    Prefix: PrefixServicePort + 'static,
    Cat: CatalogServicePort + Send + Sync + 'static,
    Op: OperatorCatalog + Send + Sync + 'static,
    Cls: EngineCompleteness,
{
    check_completeness(classifier, closed_emit(programs, operators.as_ref())?)?;
    if let Some(path) = sample_path {
        let joined_check = joined::factory::new(
            Arc::clone(catalog),
            workers.dictionaries.clone(),
            workers.kit.clone(),
        );
        bench_population::verify_joined_phase_contract(
            &joined_check,
            &workers.dictionaries,
            &workers.trees,
            path,
        )?;
    }
    check_handover_retention(&last_reader::factory::new(Off))?;
    let evaluate = bench_population::verify_cross_file_contracts(catalog, operators, programs)?;
    verify_evaluate_accessors(&evaluate, workers, programs, sample_path)
}

/// Joins an empty handover list via `CarryServicePort::Join` and checks `CarryServicePort::instruments`.
fn join_empty_handovers<D, C>(
    svc: &C,
    store: &mut BenchStore,
) -> Result<JoinedHandovers<BenchStore>, ReplayError>
where
    D: Words<Instruments = Recorder>,
    C: CarryServicePort<D>,
{
    workers::verify_recorded_span(
        CarryServicePort::instruments(svc),
        instrumentation::point_literal(b"carry.instruments_check"),
        "carry.instruments_check",
        "CarryServicePort",
    )?;
    C::Join::from((svc, store))
        .join_handovers(Handovers(Vec::new()), SeedPrefix::Empty)
        .map_err(|err| ReplayError::new(format!("empty join failed: {err:?}")))
}

/// Verifies `EvaluateServicePort` accessors and helper entry points.
fn verify_evaluate_accessors<E, I, D, O, T, A, Prefix>(
    evaluate: &E,
    workers: &Workers<I, D, O, T, A, Prefix>,
    programs: &Programs,
    sample_path: Option<&FilePath>,
) -> Result<(), ReplayError>
where
    E: EvaluateServicePort<BenchStore, Kit = Recorder>,
    I: Instruments + Clone,
    D: Words<Instruments = I>,
    O: Words<Instruments = Off>,
    T: TreesServicePort,
    A: TableServicePort + 'static,
    Prefix: PrefixServicePort + 'static,
{
    let (framing, rule) = (EvaluateServicePort::framing(evaluate), RuleOrdinal::from(2));
    if let Some(path) = sample_path {
        bench_population::verify_joined_phase_contract(
            FramingServicePort::joined(framing),
            &workers.dictionaries,
            &workers.trees,
            path,
        )?;
    }
    let (plan, emit_node) = rule_emit_node(programs, rule)?;
    let reusable = RepeatsServicePort::compute_reusable_nodes(
        EvaluateServicePort::repeats(evaluate),
        programs,
        rule,
        plan,
        emit_node,
        &CarriedNodeSet::default(),
    );
    if FramingServicePort::project_relations_for_rule(framing, programs, rule)
        .0
        .is_empty()
        || !reusable.0.is_empty()
    {
        return Err(ReplayError::new(
            "EvaluateServicePort framing/repeats failed",
        ));
    }
    check_completeness(
        EvaluateServicePort::classifier(evaluate),
        closed_emit(programs, EvaluateServicePort::operators(evaluate))?,
    )?;
    let (tree_svc, share) = (
        EvaluateServicePort::trees(evaluate),
        WorkerShare(Count::from(1)),
    );
    let (empty_tree, frozen_empty) = (tree_svc.empty(), FrozenDictionary::default());
    let dict = EvaluateServicePort::dictionaries(evaluate).layer(&frozen_empty);
    let carry_rec = Recorder::default();
    let carry_svc = carry::factory::new(
        carry_rec.clone(),
        crate::worker::dictionaries(carry_rec),
        packing::factory::new(Off),
    );
    let mut coord = Store::default().worker(share);
    let joined_empty = join_empty_handovers(&carry_svc, &mut coord)?;
    let scratch = EvaluateServicePort::open_scratch(evaluate, share, &joined_empty, &frozen_empty);
    let budget_ok = EvaluateServicePort::check_budget(evaluate)
        .map_err(|err| ReplayError::new(format!("EvaluateServicePort::check_budget: {err:?}")))?;
    let admitted = EvaluateServicePort::readiness(evaluate)
        .resolve_admitted_paths(&[], &[], &[])
        .map_err(|err| ReplayError::new(format!("EvaluateServicePort::readiness: {err:?}")))?;
    let no_kind = tree_svc
        .lookup()
        .kinds(empty_tree.as_ref())
        .next()
        .is_none();
    let ok = no_kind
        && u64::from(TextCount::from(&dict)) == 0
        && format!("{scratch:?}").contains("host_tables: 0")
        && budget_ok == BudgetCheck::Fits
        && admitted.0.is_empty();
    ok.then_some(())
        .ok_or_else(|| ReplayError::new("EvaluateServicePort accessor contract check failed"))
}

/// Verifies `HandoverRetentionServicePort::frontier` and `release_all` cleanup behavior.
fn check_handover_retention<R>(last_reader: &R) -> Result<(), ReplayError>
where
    R: LastReaderServicePort,
{
    let key = FrontierSlotKey {
        file: FileId::from(0_u32),
        binding: BindingPlace(Count::from(0_usize)),
        request: RequestPlace::from(0_u32),
    };
    let mut frontiers = FxHashMap::default();
    let empty = Arc::new(OwnedCutFrontier::Empty {
        partial: Box::new([]),
    });
    if frontiers.insert(key, empty).is_some() {
        return Err(ReplayError::new("unexpected duplicate test frontier entry"));
    }
    let ret = R::Retention::<'_, BenchStore>::from((
        last_reader,
        ReaderTracker::default(),
        FxHashMap::default(),
        frontiers,
    ));
    let live = HandoverRetentionServicePort::frontier(&ret, key);
    HandoverRetentionServicePort::release_all(&ret);
    let released = HandoverRetentionServicePort::frontier(&ret, key);
    (matches!(live, RetainedSlot::Live(_)) && matches!(released, RetainedSlot::Released))
        .then_some(())
        .ok_or_else(|| ReplayError::new("handover retention release failed"))
}

/// Builds a [`CrossFilePrepared`] harness from decoded corpus files, memberships, and kit.
fn build_cross_file_state<I, D, O, T, A, Prefix>(
    present: &str,
    files: Vec<FixtureFile>,
    memberships: Vec<(u32, u32)>,
    whole: u64,
    workers: Workers<I, D, O, T, A, Prefix>,
) -> VerifiedState<
    I,
    D,
    O,
    T,
    A,
    Prefix,
    impl CrossFileServicePort<Store = BenchStore, Stores = BenchStores, Instruments = I>
    + use<I, D, O, T, A, Prefix>,
>
where
    Prefix: PrefixServicePort + 'static,
    T: TreesServicePort,
    A: TableServicePort + 'static,
    D: Words<Instruments = I>,
    O: Words<Instruments = Off>,
    I: Instruments + Clone + 'static,
{
    let (instruments, dictionaries, trees) = (
        workers.kit.clone(),
        workers.dictionaries.clone(),
        workers.trees.clone(),
    );
    let programs = programs::build_engine_programs(present);
    let inv: Vec<_> = files
        .iter()
        .map(|file| FilePath::from(file.path.clone()))
        .collect();
    let (stores, catalog) = (
        Arc::new(Store::default()),
        Arc::new(crate::graph::relations(instruments.clone())),
    );
    let symbols = Arc::new(ryo_language::author::concepts::symbol_table::factory::new(
        crate::graph::terms(instruments.clone()),
        instruments.clone(),
    ));
    let language = Arc::new(BenchLanguagePort(
        memberships,
        PhantomData::<I>,
        workers::empty_connections(&workers, crate::walk::corpus_numbered),
        Arc::clone(&symbols),
    ));
    let writers = project_writing::factory::new(
        Arc::clone(&catalog),
        Arc::clone(&symbols),
        dictionaries.clone(),
        instruments.clone(),
    );
    let project_collect = project_collect::factory::new(
        Arc::clone(&language),
        BenchMissing,
        instruments.clone(),
        dictionaries.clone(),
        writers,
        catalog.form(),
    );
    let population = bench_population::build_bench_population(
        language,
        Arc::clone(&stores),
        Arc::clone(&catalog),
        symbols,
        dictionaries.clone(),
        instruments.clone(),
    );
    let operators = Arc::new(crate::graph::operators(Off));
    check_population(&population, &programs, &inv, whole)?;
    let classifier = ryo_engine::completeness::factory::new(instruments.clone());
    check_bench_contracts(
        &workers,
        &catalog,
        &operators,
        &programs,
        inv.first(),
        &classifier,
    )?;
    let evaluate = workers::build_bench_evaluate(
        &workers,
        Arc::clone(&stores),
        &catalog,
        &operators,
        classifier,
        trees.clone(),
        dictionaries.clone(),
    );
    let svc = ryo_engine::cross_file::factory::new(
        population,
        CrossFileWorkers {
            stores,
            carry: carry::factory::new(
                instruments.clone(),
                dictionaries.clone(),
                packing::factory::new(instruments.clone()),
            ),
            project_collect,
            framing: workers::build_bench_framing(&workers, &catalog, &operators),
            evaluate,
            last_reader: last_reader::factory::new(instruments.clone()),
        },
        dictionaries,
        ryo_engine::shard_spread::factory::new(instruments.clone()),
        instruments,
    );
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
    S: CrossFileServicePort<Store = BenchStore, Stores = BenchStores, Instruments = I>,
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
    };
    // Match the query pipeline's execute_single_slot. It plans project reach before
    // running scan shards, then evaluates the received handovers. Population is also
    // the registered first production entry. Keep fresh scans inside this shared pass
    // so replay and Divan both time them and the corpus checks observe their points.
    let pop = S::Project::from((&state.service, &observe)).project_population(
        &state.programs,
        &[RuleOrdinal::from(2)],
        mk_in(),
    );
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
        observe: &observe,
        rules: &closed,
        inventory_files: &req_files,
        files: &req_files,
        hosted: &[],
    };
    let (requests, mut retained) = (
        std::array::from_fn::<_, REQUESTS, _>(|index| {
            mk_req(u32::try_from(index).unwrap_or(u32::MAX))
        }),
        ClosedPopulations::default(),
    );
    let run = CrossFileRun {
        requests: &requests,
        bindings: &bindings,
        registered_work: Count::from(REQUESTS),
    };
    let answers = CrossFileSessionServicePort::cross_file(
        S::Session::from((&state.service, run)),
        Handovers(handovers),
        &mut retained,
    )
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
    S: CrossFileServicePort<Store = BenchStore, Stores = BenchStores, Instruments = I>,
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
    let kit = workers::bind(kit);
    move |fix: EngineFixture| {
        build_cross_file_state(
            &fix.present_word,
            fix.files,
            fix.memberships,
            fix.expected[15],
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
        let (exp, rows) = (fixture.expected, joined_rows(&fixture)?);
        let prepared = kit.prepare(fixture)?;
        let counts = if REQUESTS == 1 {
            let n = u64::try_from(rows.len()).map_err(|err| ReplayError::new(err.to_string()))?;
            [1, n, 1, exp[15]]
        } else {
            [exp[12], exp[13], exp[14], exp[15]]
        };
        Ok(Preparation {
            prepared,
            expected: ProjectionAnswers { counts, rows },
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
        match actual {
            Ok(obs) => {
                corpus::check_all(checks, &NAMES, &expected.counts, &obs.0);
                let res = verify_join::<REQUESTS>(&expected.rows, &obs.1);
                checks.check("cross-file-joined-answers", res);
            }
            Err(error) => checks.check("cross-file-joined-answers", Err(error)),
        }
    }
}

/// Time the same worker scans, handover receipt and evaluation as the component replay.
pub(crate) fn receive_and_evaluate(bencher: Bencher<'_, '_>, count: u32) {
    let files = (0_u32..count)
        .map(|i| corpus::synthetic_file(i, "target"))
        .collect();
    let memberships = (0_u32..count).map(|i| (0_u32, i)).collect();
    let state = build_cross_file_state("target", files, memberships, 1_u64, workers::bind(Off));
    assert!(state.is_ok(), "setup failed: {:?}", state.as_ref().err());
    if let Ok(state) = state {
        bencher.bench_local(|| {
            let res = hint::black_box(run_cross_file_pass::<_, _, _, _, _, _, _, 2>(&state));
            assert!(res.is_ok(), "sample failed: {:?}", res.as_ref().err());
        });
    }
}
