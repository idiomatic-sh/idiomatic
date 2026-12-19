//! Core worker, runner, budget, and cross-file collaborator factories shared by tests and replays.
use super::{catalog, plan};
use instrumentation::Instruments;
use ryo_engine::answers::interface::AnswersServicePort;
use ryo_engine::completeness::interface::CompletenessServicePort;
use ryo_engine::cross_file::concepts::carry::interface::CarryServicePort;
use ryo_engine::cross_file::concepts::evaluate::types::EvaluationServices;
use ryo_engine::cross_file::concepts::framing::interface::FramingServicePort;
use ryo_engine::cross_file::concepts::last_reader::interface::LastReaderServicePort;
use ryo_engine::cross_file::concepts::population::interface::PopulationServicePort;
use ryo_engine::cross_file::concepts::population::types::{PopulationParts, ProjectSourceParts};
use ryo_engine::cross_file::concepts::project_collect::interface::ProjectCollectServicePort;
use ryo_engine::cross_file::concepts::readiness::interface::ReadinessServicePort;
use ryo_engine::cross_file::concepts::repeats::interface::RepeatsServicePort;
use ryo_engine::cross_file::concepts::{
    carry, framing, joined, last_reader, packing, population, project_collect, project_writing,
    readiness, repeats,
};
use ryo_engine::missing::interface::MissingServicePort;
use ryo_engine::scan::concepts::file_relations;
use ryo_language::connection::concepts::language_port::interface::LanguagePortServicePort;
use ryo_operators as ops;
use ryo_operators::kernels::concepts::composite_probe::types::CompositeProbeReader;
use ryo_operators::kernels::concepts::execution_binding::interface::ExecutionBindingServicePort;
use ryo_operators::kernels::concepts::execution_policies::interface::{
    DispatchPolicies, ExecutionPoliciesServicePort,
};
use ryo_operators::kernels::concepts::paired_binding::interface::PairedBindingServicePort;
use ryo_operators::kernels::concepts::scan_bindings::interface::{
    ProbePolicies, TraversalPolicies,
};
use ryo_operators::kernels::concepts::worklist_kernel::interface::WorklistKernelServicePort;
use ryo_operators::kernels::types::SelectionPolicies;
use ryo_operators::operator_catalog::collections::operators::base::types::BaseWriter;
use ryo_operators::operator_catalog::collections::operators::project::types::ProjectWriter;
use ryo_operators::operator_catalog::collections::operators::rows::types::RowsWriter;
use ryo_operators::operator_catalog::collections::operators::union::types::UnionWriter;
use ryo_operators::operator_catalog::concepts::{
    capture_dictionary, capture_walk, occurrence_sink, operator_bindings,
};
use ryo_operators::operator_catalog::interface::OperatorCatalogServicePort;
use ryo_operators::prefix::interface::PrefixServicePort;
use ryo_operators::run::concepts::{
    node_publication, prefix_eval, prefix_match, prefix_materialize, prefix_pattern_eval,
    prefix_pattern_walk, prefix_union,
};
use ryo_operators::run::interface::RunServicePort;
use ryo_operators::worker::interface::WorkerServicePort;
use ryo_relations::catalog::interface::CatalogServicePort as _;
use ryo_symbols::intern::interface::InternServicePort;
use ryo_table::tables::interface::TablesServicePort;
use ryo_table::worker_tables::interface::WorkerTablesServicePort;
use ryo_tree::locate::interface::LocateServicePort;
use ryo_tree::tree_lookup::interface::TreeLookupServicePort;
use ryo_tree::trees::interface::TreesServicePort;
use std::sync::Arc;

/// Assembles the operator worker service bound to `recorder` and `lookup`.
pub(crate) fn worker<I, L>(recorder: I, lookup: L) -> impl WorkerServicePort
where
    I: Instruments,
    L: TreeLookupServicePort,
{
    let codec = move |instruments: I| plan::plan_snapshots(instruments);
    let prefix = move |kit: I| {
        let writers = ops::run::concepts::writers::factory::new(kit.clone());
        let pass = prefix_match::factory::new(kit.clone(), lookup);
        let walk = prefix_pattern_walk::factory::new(kit.clone(), pass.clone());
        let patterns = prefix_pattern_eval::factory::new(kit.clone(), pass.clone(), walk);
        let tables = prefix_materialize::factory::new(
            kit.clone(),
            pass.clone(),
            patterns.clone(),
            ops::run::concepts::row_groups::factory::new(kit.clone(), ProjectWriter::default()),
            writers.clone(),
        );
        let unions =
            prefix_union::factory::new(kit.clone(), patterns.clone(), tables.clone(), writers);
        let scan = prefix_eval::factory::new(kit.clone(), pass, patterns.clone(), unions.clone());
        ops::prefix::factory::new(kit, scan, patterns, tables, unions)
    };
    ops::factory::new(recorder, codec, prefix)
}

/// Assembles paired-column join binding policies.
fn paired_columns<I>(kit: I) -> impl PairedBindingServicePort + Clone + Send + Sync
where
    I: Instruments,
{
    let matcher = ops::operator_catalog::concepts::ordered_match_groups::factory::new(
        kit.clone(),
        ops::operator_catalog::concepts::ordered_match_keys::factory::new(kit.clone()),
    );
    ops::operator_catalog::concepts::paired_columns::factory::new(
        kit.clone(),
        matcher,
        ops::run::concepts::row_groups::factory::new(kit, ProjectWriter::default()),
        CompositeProbeReader::default(),
    )
}

/// Assembles the recursive worklist kernel.
fn worklist<I>(kit: I) -> impl WorklistKernelServicePort
where
    I: Instruments,
{
    ops::kernels::concepts::worklist_kernel::factory::new(
        kit.clone(),
        ops::operator_catalog::concepts::worklist_columns::factory::new(kit.clone()),
        ops::operator_catalog::concepts::worklist_lattice::factory::new(kit.clone()),
        ops::operator_catalog::concepts::worklist_traversal::factory::new(kit),
    )
}

/// Assembles operator kernel execution policies bound to `kit` and `words`.
fn execution<I>(
    kit: I,
    words: impl InternServicePort,
) -> impl ExecutionPoliciesServicePort<Execution: ExecutionBindingServicePort<Kit = I>>
where
    I: Instruments,
{
    let unary = ops::kernels::concepts::unary_binding::factory::new(
        kit.clone(),
        words,
        ops::run::concepts::row_groups::factory::new(kit.clone(), ProjectWriter::default()),
        ops::kernels::concepts::graph_index_binding::factory::new(
            kit.clone(),
            ops::kernels::concepts::graph_read_binding::factory::new(kit.clone()),
        ),
        capture_dictionary::factory::new(kit.clone(), capture_walk::factory::new(kit.clone())),
        occurrence_sink::factory::new(kit.clone()),
    );
    let writers = ops::run::concepts::writers::factory::new(kit.clone());
    let paired = paired_columns(kit.clone());
    let axis = ops::kernels::concepts::axis::factory::new(kit.clone());
    let selection = ops::kernels::concepts::selection_scan::factory::new(
        kit.clone(),
        ops::kernels::concepts::band::factory::new(kit.clone()),
        ops::kernels::concepts::band_paths::factory::new(kit.clone()),
        ops::operator_catalog::concepts::candidate_cursor::factory::new(kit.clone()),
        ops::kernels::concepts::flat_eval::factory::new(kit.clone()),
    );
    let tables = ops::run::concepts::native_tables::factory::new(kit.clone(), writers.clone());
    ops::kernels::concepts::execution_policies::factory::new(
        kit.clone(),
        node_publication::factory::new(
            kit.clone(),
            ops::run::concepts::worker_recipe::factory::new(kit.clone(), writers.clone()),
        ),
        ops::run::concepts::inputs::factory::new(kit.clone(), tables.clone(), writers.clone()),
        ops::run::concepts::native_keyed::factory::new(kit.clone(), tables),
        DispatchPolicies {
            execution: ops::kernels::concepts::kernel_execution::factory::new(kit.clone()),
            restricted: ops::kernels::concepts::restricted::factory::new(kit.clone()),
            paths: ops::kernels::concepts::selection_paths::factory::new(kit.clone()),
            seeded: ops::kernels::concepts::seeded_projection::factory::new(kit.clone()),
            activation: ops::active_kernel::factory::new(kit.clone()),
            order: ops::kernels::concepts::select_order::factory::new(kit.clone()),
            standard: ops::kernels::concepts::execute::factory::new(
                kit.clone(),
                ops::kernels::concepts::traversal::factory::new(kit.clone()),
            ),
        },
        ops::kernels::concepts::scan_bindings::factory::new(
            kit.clone(),
            TraversalPolicies {
                ordered: ops::operator_catalog::concepts::ordered_dfs_kernel::factory::new(
                    kit.clone(),
                ),
                hierarchy: axis,
                worklist: worklist(kit.clone()),
            },
            unary,
            paired.clone(),
            ops::kernels::concepts::ordered_sets_binding::factory::new(
                kit.clone(),
                paired,
                writers.clone(),
                ops::operator_catalog::concepts::output_binding::factory::new(
                    kit.clone(),
                    BaseWriter::default(),
                    RowsWriter::default(),
                    UnionWriter::default(),
                ),
            ),
            selection,
            ProbePolicies {
                keyed: ops::kernels::concepts::keyed::factory::new(kit.clone()),
                partitions: ops::kernels::concepts::partition_binding::factory::new(
                    kit,
                    writers.clone(),
                ),
            },
        ),
        writers,
    )
}

/// Assembles an operator plan runner reusing an already-built `prefix` evaluator.
pub(crate) fn runner_with_prefix<S, I, P>(store: S, prefix: P, kit: I) -> impl RunServicePort<S>
where
    S: WorkerTablesServicePort,
    I: Instruments,
    P: PrefixServicePort,
{
    let words = catalog::dictionaries(kit.clone());
    let eval = {
        let items = ops::scalar_selection::factory::new(kit.clone());
        let patterns = ops::compare::concepts::glob_pattern::factory::new(kit.clone());
        let globs = ops::compare::concepts::glob_matching::factory::new(kit.clone(), patterns);
        let scalar = ops::compare::concepts::scalar_evaluation::factory::new(kit.clone(), items);
        ops::compare::concepts::evaluation_binding::factory::new(scalar, globs, kit.clone())
    };
    let cmp = ops::compare::factory::new(eval.clone(), kit.clone());
    let op_cat = ops::operator_catalog::factory::new(
        operator_bindings::factory::new(kit.clone()),
        kit.clone(),
    );
    let kernels = ops::kernels::factory::new(
        kit.clone(),
        ops::kernels::concepts::recipe_binding::factory::new(
            &op_cat,
            cmp,
            ops::compare::concepts::binding::factory::new(kit.clone(), words.clone()),
            kit.clone(),
            SelectionPolicies {
                planner: ops::operator_catalog::concepts::select_execution::factory::new(
                    kit.clone(),
                ),
                access: ops::kernels::concepts::selection_access::factory::new(kit.clone()),
            },
            ops::kernels::concepts::select_uniqueness::factory::new(kit.clone()),
        ),
        execution(kit.clone(), words),
    );
    let evaluator = node_publication::factory::new(
        kit.clone(),
        ops::run::concepts::worker_recipe::factory::new(
            kit.clone(),
            ops::run::concepts::writers::factory::new(kit.clone()),
        ),
    );
    ops::run::factory::new(
        ops::run_driver::factory::new(
            kernels,
            ops::stops::factory::new(
                ops::stops::concepts::decision::factory::new(
                    eval,
                    ops::stops::concepts::sets::factory::new(kit.clone()),
                    kit.clone(),
                ),
                prefix,
                &kit,
            ),
            evaluator,
            ops::fact_selection::factory::new(kit.clone(), ops::write_policy::factory::new),
            kit.clone(),
        ),
        ops::frame_owner::factory::new(store, kit, ops::write_policy::factory::new),
        ops::file_run::factory::new,
    )
}

/// Unbound cross-file worker parts allowing `ryo_query::factory::new` to inject its single memory budget.
pub(crate) struct UnboundCrossFile<
    Pop,
    A,
    Transfer,
    Collect,
    Frame,
    Services,
    Prefix,
    Classifier,
    Op,
    Locate,
    Trees,
    Readers,
> {
    /// Cross-file project population service.
    pub(crate) population: Pop,
    /// Shared table store factory.
    pub(crate) stores: A,
    /// Handover join and transfer service.
    pub(crate) carry: Transfer,
    /// Closed project input collector.
    pub(crate) project_collect: Collect,
    /// Cross-file request framing service.
    pub(crate) framing: Frame,
    /// Shard evaluation service policies.
    pub(crate) evaluate_services: Services,
    /// Shared prefix evaluator passed to [`runner_with_prefix`].
    pub(crate) prefix: Prefix,
    /// Completeness classifier for shard evaluation.
    pub(crate) classifier: Classifier,
    /// Shared operator catalog for shard evaluation.
    pub(crate) operators: Arc<Op>,
    /// Line/column locator cloned per shard worker.
    pub(crate) locate: Locate,
    /// Syntax tree catalog for shard evaluation.
    pub(crate) trees: Trees,
    /// Last-reader release service.
    pub(crate) last_reader: Readers,
}

/// Assembles `Population` and unbound cross-file collaborators (no pre-bound budget) for
/// `ryo_query::factory::new`.
pub(crate) fn cross_file_wiring<F, L, M, D, I>(
    stores: Arc<F>,
    language: Arc<L>,
    missing: M,
    words: &D,
    kit: I,
) -> UnboundCrossFile<
    impl PopulationServicePort<Instruments = I> + Send + Sync + use<F, L, M, D, I>,
    Arc<F>,
    impl CarryServicePort<D> + use<F, L, M, D, I>,
    impl ProjectCollectServicePort + use<F, L, M, D, I>,
    impl FramingServicePort<I> + use<F, L, M, D, I>,
    EvaluationServices<
        F,
        impl FramingServicePort<I> + use<F, L, M, D, I>,
        impl ReadinessServicePort + use<F, L, M, D, I>,
        impl RepeatsServicePort + use<F, L, M, D, I>,
        impl AnswersServicePort + use<F, L, M, D, I>,
    >,
    impl PrefixServicePort + use<F, L, M, D, I>,
    impl CompletenessServicePort + Send + Sync + use<F, L, M, D, I>,
    impl OperatorCatalogServicePort + use<F, L, M, D, I>,
    impl LocateServicePort + use<F, L, M, D, I>,
    impl TreesServicePort + use<F, L, M, D, I>,
    impl LastReaderServicePort + use<F, L, M, D, I>,
>
where
    F: TablesServicePort + Send + Sync + 'static,
    L: LanguagePortServicePort<Instruments = I> + 'static,
    M: MissingServicePort + 'static,
    D: InternServicePort<Instruments = I> + 'static,
    I: Instruments,
{
    let cat = Arc::new(catalog::catalog(kit.clone()));
    let syms = Arc::new(catalog::symbol_table(kit.clone()));
    let tree_svc = catalog::trees(kit.clone());
    let writers = project_writing::factory::new(
        Arc::clone(&cat),
        Arc::clone(&syms),
        words.clone(),
        kit.clone(),
    );
    let project_collect = project_collect::factory::new(
        Arc::clone(&language),
        missing,
        kit.clone(),
        words.clone(),
        writers,
        cat.form(),
    );
    let population_svc = population::factory::new(
        PopulationParts {
            description: catalog::description(kit.clone()),
            projector: cat.form(),
            sources: ProjectSourceParts {
                language,
                stores: Arc::clone(&stores),
                catalog: Arc::clone(&cat),
                symbols: syms,
                dictionaries: words.clone(),
            },
        },
        |parts, kit_inner| {
            project_writing::factory::new(
                Arc::clone(&parts.catalog),
                Arc::clone(&parts.symbols),
                parts.dictionaries.clone(),
                kit_inner,
            )
        },
        kit.clone(),
    );
    let ops = Arc::new(catalog::operators(kit.clone()));
    let framing_build = || {
        framing::factory::new(
            Arc::clone(&cat),
            joined::factory::new(Arc::clone(&cat), words.clone(), kit.clone()),
            readiness::factory::new(Arc::clone(&cat), Arc::clone(&ops), kit.clone()),
            last_reader::factory::new(kit.clone()),
            file_relations::factory::new(words.clone(), catalog::table(kit.clone()), kit.clone()),
            kit.clone(),
        )
    };
    let prefix = worker(kit.clone(), tree_svc.lookup().clone()).prefix();
    let locate = tree_svc.locate();
    let evaluate_services = EvaluationServices {
        stores: Arc::clone(&stores),
        answers: ryo_engine::answers::factory::new(kit.clone()),
        framing: framing_build(),
        readiness: readiness::factory::new(Arc::clone(&cat), Arc::clone(&ops), kit.clone()),
        repeats: repeats::factory::new(Arc::clone(&cat), kit.clone()),
    };
    let classifier = ryo_engine::completeness::factory::new(kit.clone());
    UnboundCrossFile {
        population: population_svc,
        stores,
        carry: carry::factory::new(
            kit.clone(),
            words.clone(),
            packing::factory::new(kit.clone()),
        ),
        project_collect,
        framing: framing_build(),
        evaluate_services,
        prefix,
        classifier,
        operators: ops,
        locate,
        trees: tree_svc,
        last_reader: last_reader::factory::new(kit),
    }
}
