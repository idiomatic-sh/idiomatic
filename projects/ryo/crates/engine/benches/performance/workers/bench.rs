//! Shared worker setup for captured and synthetic engine workloads.
use crate::corpus::{self, FixtureFile};
use crate::fake_store::{self, Store, TestTable};
use crate::walk::EmptyHost;
use crate::{graph, worker};
use instrumentation::{Instruments, Off};
use ryo_engine::answers;
use ryo_engine::answers::types::RowKeeping;
use ryo_engine::completeness;
use ryo_engine::completeness::interface::CompletenessServicePort as EngineCompleteness;
use ryo_engine::completeness::types::CompletenessParts;
use ryo_engine::cross_file::concepts::evaluate;
use ryo_engine::cross_file::concepts::evaluate::interface::EvaluateServicePort;
use ryo_engine::cross_file::concepts::evaluate::types::EvaluationServices;
use ryo_engine::cross_file::concepts::framing;
use ryo_engine::cross_file::concepts::framing::interface::FramingServicePort;
use ryo_engine::cross_file::concepts::population;
use ryo_engine::cross_file::concepts::population::interface::PopulationServicePort;
use ryo_engine::cross_file::concepts::population::types::{PopulationParts, ProjectSourceParts};
use ryo_engine::cross_file::concepts::{joined, last_reader, project_writing, readiness, repeats};
use ryo_engine::demand;
use ryo_engine::file_visit::types::GroupKey;
use ryo_engine::missing::interface::MissingServicePort as MissingContribution;
use ryo_engine::scan::concepts::crossing_origins;
use ryo_engine::scan::concepts::crossing_origins::interface::{
    CrossingOriginsServicePort, CrossingTablesServicePort,
};
use ryo_engine::scan::concepts::crossing_origins::types::{
    BatchPopulation, CarryBatch, CarryRestriction, CrossingFilterOutcome, CrossingKeyFilter,
    CrossingLookup, CrossingRegistry, CrossingSlot, NodeColumnLookup, NodeColumnRole,
    NodeKeyFilter, SharedCarry, StageCarry,
};
use ryo_engine::scan::concepts::evaluation;
use ryo_engine::scan::concepts::evaluation::interface::EvaluationServicePort;
use ryo_engine::scan::concepts::file_inputs;
use ryo_engine::scan::concepts::file_inputs::interface::FileInputsServicePort;
use ryo_engine::scan::concepts::file_inputs::types::WordSlice;
use ryo_engine::scan::concepts::file_relations;
use ryo_engine::scan::concepts::outcomes;
use ryo_engine::scan::concepts::outcomes::interface::OutcomesServicePort;
use ryo_engine::scan::concepts::outcomes::types::CutCarry;
use ryo_engine::scan::concepts::rule_dispatch;
use ryo_engine::scan::concepts::rule_dispatch::interface::RuleDispatchServicePort;
use ryo_engine::scan::concepts::rule_eval;
use ryo_engine::scan::concepts::rule_eval::interface::RuleEvalServicePort;
use ryo_engine::scan::concepts::screening_pass;
use ryo_engine::scan::concepts::screening_pass::interface::ScreeningPassServicePort;
use ryo_engine::scan::concepts::screening_pass::types::{
    FieldVocabulary, WordProjectionMode, WordProjectionRequest,
};
use ryo_engine::scan::concepts::upfront_fill;
use ryo_engine::scan::concepts::upfront_fill::interface::UpfrontFillServicePort;
use ryo_engine::scan::concepts::word_projection;
use ryo_engine::scan::concepts::word_projection::interface::WordProjectionServicePort;
use ryo_engine::scan::types::{
    BindingPlace, CarriedBlock, CarriedInput, EnabledRule, FileBytes, FileLanguage, RequestPlace,
    ScanCounters, SyntaxGate,
};
use ryo_engine::screen::interface::ScreenServicePort;
use ryo_engine::screen::types::{NonAsciiBareWord, Verdict};
use ryo_engine::source_read::interface::SourceReadServicePort as CrossFileSource;
use ryo_engine::source_read::types::ProjectSource;
use ryo_language::NameText;
use ryo_language::author::concepts::symbol_table::interface::SymbolTableServicePort;
use ryo_language::author::concepts::symbol_table::types::Symbols;
use ryo_language::author::types::{
    ByteSlice, EntryObservation, FilePath, ObservedEntries, ObservedEntryState, ProjectSearchScope,
    RootPath, SourcePath, ToolMessage,
};
use ryo_language::connection::concepts::file_project::interface::FileProjectServicePort as FileProject;
use ryo_language::connection::concepts::language_port::interface::LanguagePortServicePort as LanguagePort;
use ryo_language::connection::types::LanguageConnection;
use ryo_operators::operator_catalog::interface::OperatorCatalogServicePort as OperatorCatalog;
use ryo_operators::prefix::interface::PrefixServicePort;
use ryo_operators::prepare::types::RuleOrdinal;
use ryo_operators::run::types::{RunCounts, StepCount};
use ryo_operators::worker::interface::WorkerServicePort as _;
use ryo_operators::worker_frame::interface::WorkerFrameServicePort as _;
use ryo_operators::worker_write::interface::WorkerWriteServicePort as _;
use ryo_plan::lower::types::{BindingNumber, BindingSlice, WorkerRule};
use ryo_programs::bind::interface::BindServicePort;
use ryo_programs::bind::types::{BindLanguage, BindRequest, BoundPrograms};
use ryo_programs::load::types::{LinkedLanguage, ProgramSymbolsView, Programs};
use ryo_relations::catalog::interface::CatalogServicePort;
use ryo_relations::catalog::types::{NodeExtent, Relation};
use ryo_replay::ReplayError;
use ryo_symbols::intern::interface::InternServicePort;
use ryo_symbols::intern::types::Dictionary;
use ryo_symbols::lookup::types::TextBytes;
use ryo_table::table::interface::TableServicePort;
use ryo_table::table::types::{CellWord, Count, Position, RowCount};
use ryo_table::table_write::interface::TableWriteServicePort as _;
use ryo_table::tables::interface::TablesServicePort as _;
use ryo_table::tables::types::WorkerShare;
use ryo_tree::tree_read::interface::TreeReadServicePort as _;
use ryo_tree::tree_read::types::FileColumns;
use ryo_tree::trees::interface::TreesServicePort;
use std::collections::HashMap;
use std::path::Path;
use std::sync::Arc;

/// Shared undeclared project search scope for empty observations.
const WORKER_UNDECLARED_SCOPE: ProjectSearchScope = ProjectSearchScope::Undeclared;

/// The project has no per-file connections. Use the corpus worker type without opening a worker.
pub(crate) fn empty_connections<I, D, O, T, A, Prefix, W>(
    _: &Workers<I, D, O, T, A, Prefix>,
    _: impl Fn(Arc<HashMap<u32, FixtureFile>>, I, D, T) -> Result<W, ReplayError>,
) -> [LanguageConnection<W, EmptyHost>; 0] {
    []
}

/// [`MissingContribution`] and [`FileProject`] doubles for cross-file runs.
pub(crate) struct BenchMissing;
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
        ObservedEntries::from(
            paths
                .iter()
                .map(|path| EntryObservation {
                    path: path.clone(),
                    state: ObservedEntryState::File,
                })
                .collect::<Vec<_>>(),
        )
    }
    fn search_scope(&self) -> &ProjectSearchScope {
        &WORKER_UNDECLARED_SCOPE
    }
}
impl CrossFileSource for BenchMissing {
    fn read_bytes(&self, _path: SourcePath<'_>) -> ProjectSource {
        ProjectSource::Unavailable
    }
}

/// Services selected before the recording clock starts.
#[derive(Clone)]
pub(crate) struct Workers<I, D, O, T, A, Prefix> {
    /// Prefix evaluator sharing the selected file lookup.
    pub(crate) prefix: Prefix,
    /// Recorder shared with the engine worker.
    pub(crate) kit: I,
    /// Record literal preparation and per-file dictionary operations on this worker.
    pub(crate) dictionaries: D,
    /// Infrastructure outside the selected component's measurement scope.
    pub(crate) unmeasured: O,
    /// Reusable file readers and syntax lookups.
    pub(crate) trees: T,
    /// Table services sharing the worker's recorder.
    pub(crate) table: A,
}

/// Bind the recording worker and the independent setup dictionaries before replay.
pub(crate) fn bind<I>(
    kit: I,
) -> Workers<
    I,
    impl InternServicePort<Instruments = I>,
    impl InternServicePort<Instruments = Off>,
    impl TreesServicePort,
    impl TableServicePort + 'static,
    impl PrefixServicePort,
>
where
    I: Instruments,
{
    let trees = fake_store::trees(kit.clone());
    let prefix = worker::worker(kit.clone(), trees.lookup().clone()).prefix();
    Workers {
        trees,
        prefix,
        table: fake_store::table(kit.clone()),
        dictionaries: worker::dictionaries(kit.clone()),
        unmeasured: worker::dictionaries(Off),
        kit,
    }
}

/// Verifies `CrossingOriginsServicePort` registration and shared empty carry state.
fn verify_crossing_registry<O>(
    origins: &O,
    bound: &BoundPrograms,
) -> Result<CrossingLookup, ReplayError>
where
    O: CrossingOriginsServicePort,
{
    let mut registry = CrossingRegistry::default();
    let binding = BindingNumber(Count::from(2_usize));
    O::register(origins, &mut registry, bound, binding);
    let CrossingLookup::Registered(out_id) = O::output_of(
        origins,
        &registry,
        CrossingSlot {
            binding,
            index: Count::from(0_usize),
        },
    ) else {
        return Err(ReplayError::new(
            "split rule crossing 0 must register in CrossingRegistry",
        ));
    };
    let mut empty_batch = CarryBatch::<TestTable>::default();
    O::record_shared_empty(origins, &mut empty_batch, out_id);
    if O::shared_input(origins, &empty_batch, out_id) != SharedCarry::Recorded(CarriedInput::Empty)
    {
        return Err(ReplayError::new("record_shared_empty did not record empty"));
    }
    Ok(CrossingLookup::Registered(out_id))
}

/// Verifies `CrossingOriginsServicePort` and `CrossingTablesServicePort` contracts with `Off`.
fn verify_crossing_contracts<O>(
    origins: &O,
    bound: &BoundPrograms,
    tree_cols: &FileColumns,
) -> Result<(), ReplayError>
where
    O: CrossingOriginsServicePort,
{
    let CrossingLookup::Registered(out_id) = verify_crossing_registry(origins, bound)? else {
        return Err(ReplayError::new("missing registered crossing output"));
    };
    let fn_shape = corpus::relation_shape(Relation::Function);
    let NodeColumnLookup::Found(id_col) =
        O::find_node_column(origins, &fn_shape, NodeColumnRole::Id)
    else {
        return Err(ReplayError::new("function shape must contain Id column"));
    };
    let limit = O::extent_limit(origins, tree_cols, NodeExtent::Embedded);
    if O::ancestors_of(origins, tree_cols, &[Position::from(2_u32)], limit).len() < 2 {
        return Err(ReplayError::new(
            "ancestors_of failed to return nested parent nodes",
        ));
    }
    let stores = Store::default();
    let reader_store = stores.worker(WorkerShare(Count::from(1)));
    let mut runner = worker::runner(stores.worker(WorkerShare(Count::from(1))), Off);
    let table = {
        let mut write_buf = runner.writes();
        let prepared = write_buf.prepare(&fn_shape);
        let mut row_sink = write_buf.write(&prepared, RowCount::from(1_usize));
        row_sink.row(&[
            CellWord::from(2_u64),
            CellWord::from(0_u64),
            CellWord::from(0_u64),
            CellWord::from(0_u64),
        ]);
        row_sink.finish()
    };
    let CrossingFilterOutcome::Matched(entry) = ({
        let mut write_buf = runner.writes();
        let mut tables = O::Tables::from((origins, &reader_store, &mut write_buf));
        if CrossingTablesServicePort::table_row_count(&tables, &table) != RowCount::from(1_usize) {
            return Err(ReplayError::new("table_row_count returned wrong row count"));
        }
        let ids = CrossingTablesServicePort::extract_filtered_node_ids(
            &tables,
            &table,
            RowCount::from(1_usize),
            id_col,
            &[],
            limit,
        );
        if ids != vec![Position::from(2_u32)] {
            return Err(ReplayError::new(
                "extract_filtered_node_ids mismatched row 0",
            ));
        }
        CrossingTablesServicePort::filter_crossing_table(
            &mut tables,
            &fn_shape,
            table,
            RowCount::from(1_usize),
            CrossingKeyFilter::Nodes(NodeKeyFilter {
                column: id_col,
                allowed: &ids,
            }),
            &[],
        )
    }) else {
        return Err(ReplayError::new(
            "filter_crossing_table dropped matching row",
        ));
    };
    let mut batch = CarryBatch::default();
    let mut next_block = CarriedBlock::from(0_u32);
    let retained = [id_col];
    let _staged = O::stage_entry(
        origins,
        &mut batch,
        StageCarry {
            output: CrossingLookup::Registered(out_id),
            restriction: CarryRestriction::Unrestricted,
            table: entry.table,
            row_count: entry.rows,
            retained: &retained,
            ownership: entry.ownership,
        },
        &mut next_block,
    );
    if O::population(origins, &batch) != BatchPopulation::NonEmpty
        || !matches!(
            O::shared_input(origins, &batch, out_id),
            SharedCarry::Recorded(CarriedInput::Block(_))
        )
    {
        return Err(ReplayError::new(
            "stage_entry failed to record shared block",
        ));
    }
    let mut rel_writes = runner.writes();
    let mut rel_tables = O::Tables::from((origins, &reader_store, &mut rel_writes));
    CrossingTablesServicePort::release_owned(&mut rel_tables, batch);
    Ok(())
}

/// Verifies `word_projection` and `screening_pass` service port contracts with `Off`.
fn build_and_verify_pass<W, T, Sc>(
    dict_svc: &W,
    trees: &T,
    screen_svc: Sc,
    words: &mut Dictionary,
) -> Result<
    (
        impl ScreeningPassServicePort<Off>,
        impl UpfrontFillServicePort + Send + Sync + Clone,
        impl FileInputsServicePort + Clone + Send + Sync,
    ),
    ReplayError,
>
where
    W: InternServicePort<Instruments = Off> + Clone,
    T: TreesServicePort,
    Sc: ScreenServicePort + Send + Sync,
{
    let projection = word_projection::factory::new(dict_svc.clone(), Off);
    let mut field_buf = WordSlice::default();
    WordProjectionServicePort::refresh_file_fields(
        &projection,
        &[NameText::from("callee")],
        FieldVocabulary::PerFile,
        words,
        &mut field_buf,
    );
    if field_buf.0.len() != 1 {
        return Err(ReplayError::new(
            "refresh_file_fields failed to project fields",
        ));
    }
    let table_svc = fake_store::table(Off);
    let relations = file_relations::factory::new(dict_svc.clone(), table_svc, Off);
    let inputs_svc = file_inputs::factory::new(
        relations,
        trees.lookup().clone(),
        demand::factory::new(Off),
        Off,
    );
    let upfront = upfront_fill::factory::new(inputs_svc.clone(), Off);
    let symbols_svc =
        ryo_language::author::concepts::symbol_table::factory::new(graph::terms(Off), Off);
    let pass = screening_pass::factory::new(
        screen_svc,
        ryo_language::author::concepts::symbol_table::factory::new(graph::terms(Off), Off),
        projection,
        upfront.clone(),
        Off,
    );
    let _screen = ScreeningPassServicePort::screen(&pass);
    let mut syms = Symbols::default();
    let sym = symbols_svc.intern_derived(
        &mut syms,
        ByteSlice::from(b"".as_slice()),
        NameText::from("target"),
    );
    let _reserved = dict_svc.reserve(words, TextBytes::from(b"".as_slice()));
    let (mut cache, mut out) = (Vec::new(), Vec::new());
    if ScreeningPassServicePort::project_position_words(
        &pass,
        &[sym],
        &syms,
        WordProjectionRequest {
            source_bytes: FileBytes::from(b"".as_slice()),
            mode: WordProjectionMode::FindOnly,
        },
        words,
        &mut cache,
        &mut out,
    ) != NonAsciiBareWord::Absent
        || out.len() != 1
    {
        return Err(ReplayError::new("project_position_words contract failed"));
    }
    Ok((pass, upfront, inputs_svc))
}

/// Verifies `word_projection`, `screening_pass`, `outcomes`, `crossing_origins`, `rule_eval`,
/// `rule_dispatch`, and `evaluation` service port contracts with `Off` instruments.
pub(crate) fn verify_scan_contracts<B, Sc>(
    programs: &Programs,
    linked: &LinkedLanguage,
    binder: &B,
    screen_svc: Sc,
) -> Result<(), ReplayError>
where
    B: BindServicePort,
    Sc: ScreenServicePort + Send + Sync,
{
    let dict_svc = worker::dictionaries(Off);
    let trees = fake_store::trees(Off);
    let mut tree = trees.empty();
    let fixture = corpus::synthetic_file(0_u32, "target");
    let writer = tree.writer(Count::from(64));
    corpus::write_file_tree(writer, &fixture.events);
    let _done = writer.finished();
    let tree_cols = tree.as_ref();

    let mut words = dict_svc.seeded(ProgramSymbolsView::from(programs).0);
    let rules = [0_u32, 1, 2].map(|ord| WorkerRule {
        rule: RuleOrdinal::from(ord),
        given: Vec::new(),
        binding: BindingNumber(Count::from(usize::try_from(ord).unwrap_or(0))),
        slice: BindingSlice::Ordinary,
    });
    let bound = binder.bind(
        programs,
        BindRequest {
            language: BindLanguage::Claimed(linked),
            bindings: &rules,
            kind_words: &[],
        },
        &mut words,
    );

    let origins = crossing_origins::factory::new(Off);
    verify_crossing_contracts(&origins, &bound, tree_cols)?;
    let (pass, upfront, inputs_svc) =
        build_and_verify_pass(&dict_svc, &trees, screen_svc, &mut words)?;

    let outcomes = outcomes::factory::new(Off);
    let enabled = EnabledRule {
        binding: BindingPlace(Count::from(0_usize)),
        syntax: SyntaxGate::AnySyntax,
        rows: RowKeeping::EveryRow,
        request: RequestPlace::from(0_u32),
    };
    let enabled_second = EnabledRule {
        request: RequestPlace::from(1_u32),
        ..enabled
    };
    let (mut queued, mut counters) = (Vec::new(), ScanCounters::default());
    OutcomesServicePort::witness_empty_request(&outcomes, &enabled, &mut queued);
    let _empty = OutcomesServicePort::finish_cut_rule_frontier(
        &outcomes,
        &enabled_second,
        GroupKey {
            load: Count::from(0_usize),
            language: FileLanguage::Unclaimed,
        },
        CutCarry::Empty,
        Vec::new(),
        &mut queued,
        &mut counters,
    )
    .map_err(|err| ReplayError::new(format!("outcomes frontier check failed: {err:?}")))?;
    if queued.len() != 2 {
        return Err(ReplayError::new(
            "outcomes frontier queueing count mismatched",
        ));
    }

    let rule_eval = rule_eval::factory::new::<Store, _>(
        answers::factory::new(Off),
        completeness::factory::new(Off),
        graph::operators(Off),
        inputs_svc,
        Off,
    );
    let _pub = RuleEvalServicePort::publisher(&rule_eval);
    let _cls = RuleEvalServicePort::classifier(&rule_eval);
    if RuleEvalServicePort::child_rows(&rule_eval, tree_cols, Position::from(0_u32)).count() != 1 {
        return Err(ReplayError::new("child_rows failed on parent node 0"));
    }

    let rule_dispatch = rule_dispatch::factory::new(rule_eval, outcomes, origins, Off);
    let _ori = RuleDispatchServicePort::origins(&rule_dispatch);
    if RuleDispatchServicePort::verdict(&rule_dispatch, &[Verdict::Skip], Count::from(0_usize))
        != Verdict::Skip
        || RuleDispatchServicePort::verdict(&rule_dispatch, &[Verdict::Skip], Count::from(1_usize))
            != Verdict::Run
    {
        return Err(ReplayError::new(
            "RuleDispatchServicePort::verdict out-of-range fallback failed",
        ));
    }
    RuleDispatchServicePort::record_run_counts(
        &rule_dispatch,
        RunCounts {
            step_runs: StepCount::from(1_u64),
            nodes_made: StepCount::from(2_u64),
        },
        &mut counters,
    );
    if counters.step_runs != StepCount::from(1_u64) {
        return Err(ReplayError::new(
            "record_run_counts did not accumulate counts",
        ));
    }

    let eval_svc = evaluation::factory::new(pass, rule_dispatch, upfront, Off);
    let _inst = EvaluationServicePort::instruments(&eval_svc);
    Ok(())
}

/// Constructs a [`PopulationServicePort`] instance for cross-file benchmarks.
pub(crate) fn build_bench_population<L, Cat, Sym, D, I>(
    language: Arc<L>,
    stores: Arc<Store>,
    catalog: Arc<Cat>,
    symbols: Arc<Sym>,
    dictionaries: D,
    instruments: I,
) -> impl PopulationServicePort<Instruments = I, Sources = ProjectSourceParts<L, Store, Cat, Sym, D>>
+ Send
+ Sync
where
    L: LanguagePort<Instruments = I>,
    Cat: CatalogServicePort + Send + Sync,
    Sym: SymbolTableServicePort + Send + Sync,
    D: InternServicePort<Instruments = I>,
    I: Instruments + Clone,
{
    population::factory::new(
        PopulationParts {
            description: ryo_relations::description::factory::new(instruments.clone()),
            projector: catalog.form(),
            sources: ProjectSourceParts {
                language,
                stores,
                catalog,
                symbols,
                dictionaries,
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
        instruments,
    )
}

/// Constructs one framing service instance wired to the corpus catalog, operators, and dictionaries.
pub(crate) fn build_bench_framing<I, D, O, T, A, Prefix, Cat, Op>(
    workers: &Workers<I, D, O, T, A, Prefix>,
    catalog: &Arc<Cat>,
    operators: &Arc<Op>,
) -> impl FramingServicePort<I> + use<I, D, O, T, A, Prefix, Cat, Op>
where
    I: Instruments + Clone + 'static,
    D: InternServicePort<Instruments = I>,
    O: InternServicePort<Instruments = Off>,
    T: TreesServicePort,
    A: TableServicePort + 'static,
    Prefix: PrefixServicePort + 'static,
    Cat: CatalogServicePort + Send + Sync + 'static,
    Op: OperatorCatalog + Send + Sync + 'static,
{
    let instruments = workers.kit.clone();
    let dictionaries = workers.dictionaries.clone();
    framing::factory::new(
        Arc::clone(catalog),
        joined::factory::new(
            Arc::clone(catalog),
            dictionaries.clone(),
            instruments.clone(),
        ),
        readiness::factory::new(
            Arc::clone(catalog),
            Arc::clone(operators),
            instruments.clone(),
        ),
        last_reader::factory::new(instruments.clone()),
        file_relations::factory::new(dictionaries, workers.table.clone(), instruments.clone()),
        instruments,
    )
}

/// Assembles the [`EvaluateServicePort`] collaborator for cross-file benchmarks.
pub(crate) fn build_bench_evaluate<I, D, O, T, A, Prefix, Cat, Op, C>(
    workers: &Workers<I, D, O, T, A, Prefix>,
    stores: Arc<Store>,
    catalog: &Arc<Cat>,
    operators: &Arc<Op>,
    classifier: C,
    trees: T,
    dictionaries: D,
) -> impl EvaluateServicePort<Store, Locate = T::Locate, Kit = I> + use<I, D, O, T, A, Prefix, Cat, Op, C>
where
    Prefix: PrefixServicePort + 'static,
    T: TreesServicePort,
    A: TableServicePort + 'static,
    D: InternServicePort<Instruments = I> + 'static,
    O: InternServicePort<Instruments = Off> + 'static,
    I: Instruments + Clone + 'static,
    Cat: CatalogServicePort + Send + Sync + 'static,
    Op: OperatorCatalog + Send + Sync + 'static,
    C: EngineCompleteness + Send + Sync + 'static,
{
    let instruments = workers.kit.clone();
    let prefix = workers.prefix.clone();
    let unmeasured = workers.unmeasured.clone();
    evaluate::factory::new(
        EvaluationServices {
            stores,
            answers: answers::factory::new(instruments.clone()),
            framing: build_bench_framing(workers, catalog, operators),
            last_reader: last_reader::factory::new(instruments.clone()),
            readiness: readiness::factory::new(
                Arc::clone(catalog),
                Arc::clone(operators),
                instruments.clone(),
            ),
            repeats: repeats::factory::new(Arc::clone(catalog), instruments.clone()),
        },
        CompletenessParts {
            runner: move |store| {
                worker::runner_with(store, Off, prefix.clone(), unmeasured.clone())
            },
            operators: Arc::clone(operators),
            classifier,
        },
        trees.locate(),
        ryo_engine::rule_budget::factory::new(instruments.clone()),
        instruments,
        dictionaries,
        trees,
    )
}
