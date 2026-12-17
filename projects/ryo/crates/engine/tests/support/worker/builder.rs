//! Program and input construction for executable worker examples.
use instrumentation::{Instruments, Off};
use ops::compare::concepts::binding::interface::BindingServicePort;
use ops::compare::concepts::evaluation_binding::interface::EvaluationBindingServicePort;
use ops::compare::concepts::glob_compiler::interface::GlobCompilerServicePort;
use ops::kernel_prepare::interface::KernelPrepareServicePort;
use ops::kernels::concepts::axis_binding::interface::AxisBindingServicePort;
use ops::kernels::concepts::execution_binding::interface::ExecutionBindingServicePort;
use ops::kernels::concepts::execution_policies::interface::DispatchPolicies;
use ops::kernels::concepts::execution_policies::interface::ExecutionPoliciesServicePort;
use ops::kernels::concepts::paired_binding::interface::PairedBindingServicePort;
use ops::kernels::concepts::scan_bindings::interface::{ProbePolicies, TraversalPolicies};
use ops::kernels::concepts::select_uniqueness::interface::SelectUniquenessServicePort;
use ops::kernels::concepts::selection_access::interface::SelectionAccessServicePort;
use ops::kernels::concepts::selection_binding::interface::SelectionBindingServicePort;
use ops::kernels::concepts::unary_binding::interface::UnaryBindingServicePort;
use ops::kernels::concepts::worklist_kernel::interface::WorklistKernelServicePort;
use ops::operator_catalog::collections::operators::base::types::BaseWriter;
use ops::operator_catalog::collections::operators::rows::types::RowsWriter;
use ops::operator_catalog::collections::operators::union::types::UnionWriter;
use ops::operator_catalog::concepts::capture_dictionary;
use ops::operator_catalog::concepts::capture_dictionary::interface::CaptureDictionaryServicePort as CaptureDictionary;
use ops::operator_catalog::concepts::capture_walk;
use ops::operator_catalog::concepts::occurrence_sink;
use ops::operator_catalog::concepts::occurrence_sink::interface::OccurrenceSinkServicePort as OccurrenceSink;
use ops::operator_catalog::concepts::operator_bindings::interface::OperatorBindingsServicePort;
use ops::operator_catalog::concepts::operator_selection::interface::OperatorSelectionServicePort;
use ops::operator_catalog::interface::OperatorCatalogServicePort;
use ops::prepare::concepts::prefix_compilation::interface::PrefixCompilationServicePort;
use ops::prepare::concepts::{demands, graph_binding, stop_meta, subgraph};
use ops::prepare::concepts::{
    prefix_anchors, prefix_compilation, prefix_expand, prefix_fields, prefix_joins,
    prefix_patterns, prefix_predicates, prefix_probes, prefix_semijoins,
};
use ops::prepare::concepts::{prefix_pattern_snapshot, prefix_snapshot, step_snapshot};
use ops::run::concepts::node_publication::interface::NodePublicationServicePort;
use ops::run::concepts::writers::interface::WritersServicePort;
use ops::run::concepts::{
    prefix_eval, prefix_match, prefix_materialize, prefix_pattern_eval, prefix_pattern_walk,
    prefix_union,
};
use ops::run::interface::RunServicePort;
use ops::scalar_bindings::interface::ScalarBindingsServicePort;
use ops::snapshot;
use ryo_operators as ops;
use ryo_operators::compare::concepts::glob_matching::interface::GlobMatchingServicePort;
use ryo_operators::file_resources::interface::FileResourcesServicePort;
use ryo_operators::file_resources::types::CapturePath;
use ryo_operators::file_resources::types::OpenFileBytes;
use ryo_operators::file_run::interface::FileSessionServicePort as _;
use ryo_operators::kernels::concepts::composite_probe::types::CompositeProbeReader;
use ryo_operators::kernels::interface::KernelsServicePort;
use ryo_operators::kernels::types::SelectionPolicies;
use ryo_operators::operator_catalog::collections::operators::project::types::ProjectWriter;
use ryo_operators::operator_catalog::concepts::operator_bindings;
use ryo_operators::operator_catalog::errors::OperatorFault;
use ryo_operators::operator_catalog::types::OperatorCall;
use ryo_operators::plan_inputs::interface::PlanInputsServicePort;
use ryo_operators::prefix::interface::PrefixServicePort;
use ryo_operators::prepare::concepts::logical_program::interface::LogicalProgramServicePort;
use ryo_operators::prepare::interface::PrepareServicePort;
use ryo_operators::prepare::types::BoundObservationPlace;
use ryo_operators::prepare::types::Demand;
use ryo_operators::prepare::types::FrontierPlace;
use ryo_operators::prepare::types::HostedNumber;
use ryo_operators::prepare::types::InputNumber;
use ryo_operators::prepare::types::LogicalNode;
use ryo_operators::prepare::types::LogicalProgram;
use ryo_operators::prepare::types::PlanInput;
use ryo_operators::prepare::types::PlanInputList;
use ryo_operators::prepare::types::PreparedProgram;
use ryo_operators::prepare::types::StepScope;
use ryo_operators::relation_fill::interface::RelationFillServicePort;
use ryo_operators::render_rows::interface::RenderRowsServicePort;
use ryo_operators::render_rows::types::RenderOutcome;
use ryo_operators::render_rows::types::RenderRequest;
use ryo_operators::run::types::AdmittedSubjects;
use ryo_operators::run::types::FactRows;
use ryo_operators::run::types::HeldRows;
use ryo_operators::run::types::NativeExtent;
use ryo_operators::run::types::NodeTable;
use ryo_operators::run::types::RunPhase;
use ryo_operators::run::types::TextCarriage;
use ryo_operators::run::types::TraversalFieldWords;
use ryo_operators::scalar_selection;
use ryo_operators::scalar_selection::interface::ScalarSelectionServicePort;
use ryo_operators::steps::types::PlanNodeId;
use ryo_operators::steps::types::RelationInput;
use ryo_operators::worker::interface::WorkerServicePort;
use ryo_operators::worker_write::interface::WorkerWriteServicePort;
use ryo_relations::catalog::interface::CatalogServicePort;
use ryo_relations::terms::collections::vocabularies;
use ryo_symbols::intern::interface::InternServicePort;
use ryo_symbols::intern::types::Dictionary;
use ryo_symbols::lookup::types::{FrozenDictionary, TextBytes, TextId, TextLookup};
use ryo_table::table::schema::Shape;
use ryo_table::table::types::CellWord;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;
use ryo_tree::tree_lookup::interface::TreeLookupServicePort;
use ryo_tree::tree_read::interface::TreeReadServicePort;
use ryo_tree::tree_read::types::FileColumns;
use ryo_tree::trees::interface::TreesServicePort as _;
use std::collections::BTreeMap;
use std::path::Path;
use std::sync::Arc;

/// Bind the built-in vocabulary to the recorder selected by the test or replay.
pub(crate) fn operator_catalog(
    kit: impl Instruments,
) -> impl OperatorCatalogServicePort
+ OperatorSelectionServicePort<Items: OperatorBindingsServicePort + Clone + Send + Sync> {
    ops::operator_catalog::factory::new(operator_bindings::factory::new(kit.clone()), kit)
}

/// Use one matcher for ordered groups and paired readers in this worker.
pub(crate) fn paired_columns(
    kit: impl Instruments,
) -> impl PairedBindingServicePort + Clone + Send + Sync {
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

/// Configure native unary operations before instrumenting a dispatch.
pub(crate) fn unary(
    kit: impl Instruments,
    words: impl InternServicePort,
) -> impl UnaryBindingServicePort + Clone + Send + Sync {
    unary_with(
        kit.clone(),
        words,
        capture_dictionary::factory::new(kit.clone(), capture_walk::factory::new(kit.clone())),
        occurrence_sink::factory::new(kit),
    )
}
/// Supply the two selected capture policies to the normal worker factory.
pub(crate) fn unary_with(
    kit: impl Instruments,
    words: impl InternServicePort,
    dictionary: impl CaptureDictionary + Clone + Send + Sync,
    occurrences: impl OccurrenceSink + Clone + Send + Sync,
) -> impl UnaryBindingServicePort + Clone + Send + Sync {
    ops::kernels::concepts::unary_binding::factory::new(
        kit.clone(),
        words,
        ops::run::concepts::row_groups::factory::new(kit.clone(), ProjectWriter::default()),
        ops::kernels::concepts::graph_index_binding::factory::new(
            kit.clone(),
            ops::kernels::concepts::graph_read_binding::factory::new(kit),
        ),
        dictionary,
        occurrences,
    )
}
/// Select each execution collaborator before binding the worker.
pub(crate) fn execution<I>(
    kit: I,
    words: impl InternServicePort,
) -> impl ExecutionPoliciesServicePort<Execution: ExecutionBindingServicePort<Kit = I>>
where
    I: Instruments,
{
    execution_with_unary(kit.clone(), unary(kit, words))
}
/// Retain every native scan choice outside the selected unary worker.
fn execution_with_unary<I>(
    kit: I,
    unary: impl UnaryBindingServicePort + Clone + Send + Sync,
) -> impl ExecutionPoliciesServicePort<Execution: ExecutionBindingServicePort<Kit = I>>
where
    I: Instruments,
{
    execution_with_scans(
        kit.clone(),
        unary,
        ops::run::concepts::writers::factory::new(kit.clone()),
        paired_columns(kit.clone()),
        ops::kernels::concepts::axis::factory::new(kit.clone()),
        ops::kernels::concepts::selection_scan::factory::new(
            kit.clone(),
            ops::kernels::concepts::band::factory::new(kit.clone()),
            ops::kernels::concepts::band_paths::factory::new(kit.clone()),
            ops::operator_catalog::concepts::candidate_cursor::factory::new(kit.clone()),
            ops::kernels::concepts::flat_eval::factory::new(kit),
        ),
    )
}
/// Bind the same worker with caller-supplied scan and output policies.
pub(crate) fn execution_with_scans<I>(
    kit: I,
    unary: impl UnaryBindingServicePort + Clone + Send + Sync,
    writers: impl WritersServicePort + Clone + Send + Sync,
    paired: impl PairedBindingServicePort + Clone + Send + Sync,
    axis: impl AxisBindingServicePort + Clone + Send + Sync,
    selection: impl SelectionBindingServicePort + Clone + Send + Sync,
) -> impl ExecutionPoliciesServicePort<Execution: ExecutionBindingServicePort<Kit = I>>
where
    I: Instruments,
{
    let tables = ops::run::concepts::native_tables::factory::new(kit.clone(), writers.clone());
    ops::kernels::concepts::execution_policies::factory::new(
        kit.clone(),
        ops::run::concepts::node_publication::factory::new(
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

/// Use the same recorder for compiled alternatives and interpreted patterns.
pub(crate) fn globs<I>(kit: &I) -> impl GlobMatchingServicePort + Clone + use<I>
where
    I: Instruments,
{
    let patterns = ops::compare::concepts::glob_pattern::factory::new(kit.clone());
    ops::compare::concepts::glob_matching::factory::new(kit.clone(), patterns)
}

/// Choose the native scalar evaluator for worker fixtures.
pub(crate) fn evaluation<I, Fns>(
    items: Fns,
    kit: &I,
) -> impl EvaluationBindingServicePort
+ ScalarBindingsServicePort<Selection = Fns>
+ GlobCompilerServicePort
+ Clone
+ use<I, Fns>
where
    I: Instruments,
    Fns: ScalarSelectionServicePort + Clone,
{
    let scalar = ops::compare::concepts::scalar_evaluation::factory::new(kit.clone(), items);
    ops::compare::concepts::evaluation_binding::factory::new(scalar, globs(kit), kit.clone())
}

/// Compose the native scalar vocabulary and evaluator with the fixture's observer.
pub(crate) fn native_evaluation<I>(
    kit: &I,
) -> impl EvaluationBindingServicePort
+ ScalarBindingsServicePort<Selection: ScalarSelectionServicePort + Clone + Send + Sync>
+ GlobCompilerServicePort
+ Clone
+ use<I>
where
    I: Instruments,
{
    evaluation(scalar_selection::factory::new(kit.clone()), kit)
}

/// Choose the snapshot and scan policies at the executable test and replay boundary.
pub(crate) fn worker<I, L>(recorder: I, lookup: L) -> impl WorkerServicePort
where
    I: Instruments,
    L: TreeLookupServicePort,
{
    let codec = move |instruments: I| {
        let steps = step_snapshot::factory::new(instruments.clone());
        let patterns = prefix_pattern_snapshot::factory::new(instruments.clone());
        let prefixes = prefix_snapshot::factory::new(steps.clone(), patterns, instruments.clone());
        snapshot::factory::new(steps, prefixes, instruments)
    };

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
/// Keep recipe lookups and frame publications on the observer selected by this fixture.
pub(crate) fn evaluator(
    kit: impl Instruments,
) -> impl NodePublicationServicePort + Clone + Send + Sync {
    ops::run::concepts::node_publication::factory::new(
        kit.clone(),
        ops::run::concepts::worker_recipe::factory::new(
            kit.clone(),
            ops::run::concepts::writers::factory::new(kit),
        ),
    )
}

/// Choose each worklist policy before the scan opens its first table.
pub(crate) fn worklist(kit: impl Instruments) -> impl WorklistKernelServicePort {
    ops::kernels::concepts::worklist_kernel::factory::new(
        kit.clone(),
        ops::operator_catalog::concepts::worklist_columns::factory::new(kit.clone()),
        ops::operator_catalog::concepts::worklist_lattice::factory::new(kit.clone()),
        ops::operator_catalog::concepts::worklist_traversal::factory::new(kit),
    )
}
/// Bind dictionary operations to the recorder chosen by the fixture.
pub(crate) fn dictionaries<I>(instruments: I) -> impl InternServicePort<Instruments = I>
where
    I: Instruments,
{
    let history = ryo_symbols::history::factory::new(instruments.clone());
    let lookup = ryo_symbols::lookup::factory::new(instruments.clone(), history);
    ryo_symbols::factory::new(instruments, lookup)
}

/// Bind the same evaluation policy to short-circuiting and materialization.
pub(crate) fn runner<S: Tables, I: Instruments>(store: S, kit: I) -> impl RunServicePort<S> {
    let lookup = super::fake_store::trees(kit.clone()).lookup().clone();
    let prefix = worker(kit.clone(), lookup).prefix();
    runner_with(store, kit.clone(), prefix, dictionaries(kit))
}

pub(crate) fn runner_with<S: Tables, I: Instruments>(
    store: S,
    kit: I,
    prefix: impl PrefixServicePort,
    dictionaries: impl InternServicePort<Instruments = I>,
) -> impl RunServicePort<S> {
    runner_with_sessions(
        store,
        kit,
        prefix,
        dictionaries,
        ops::file_run::factory::new,
    )
}
pub(crate) fn runner_with_sessions<
    S: Tables,
    I: Instruments,
    Files: ops::file_run::interface::FileRunServicePort<Kit = I>,
>(
    store: S,
    kit: I,
    prefix: impl PrefixServicePort,
    dictionaries: impl InternServicePort<Instruments = I>,
    sessions: impl FnOnce(I) -> Files,
) -> impl RunServicePort<S> {
    let evaluation = native_evaluation(&kit);
    let compare = ops::compare::factory::new(evaluation.clone(), kit.clone());
    let kernels = ryo_operators::kernels::factory::new(
        kit.clone(),
        ryo_operators::kernels::concepts::recipe_binding::factory::new(
            &operator_catalog(kit.clone()),
            compare,
            ryo_operators::compare::concepts::binding::factory::new(
                kit.clone(),
                dictionaries.clone(),
            ),
            kit.clone(),
            SelectionPolicies {
                planner: ops::operator_catalog::concepts::select_execution::factory::new(
                    kit.clone(),
                ),
                access: ops::kernels::concepts::selection_access::factory::new(kit.clone()),
            },
            ops::kernels::concepts::select_uniqueness::factory::new(kit.clone()),
        ),
        execution(kit.clone(), dictionaries.clone()),
    );
    let driver = ops::run::factory::new(
        ops::run_driver::factory::new(
            kernels.clone(),
            ryo_operators::stops::factory::new(
                ryo_operators::stops::concepts::decision::factory::new(
                    evaluation,
                    ryo_operators::stops::concepts::sets::factory::new(kit.clone()),
                    kit.clone(),
                ),
                prefix,
                &kit,
            ),
            evaluator(kit.clone()),
            ops::fact_selection::factory::new(kit.clone(), ops::write_policy::factory::new),
            kit.clone(),
        ),
        ops::frame_owner::factory::new(store, kit.clone(), ops::write_policy::factory::new),
        sessions,
    );
    driver
}
/// Inject the same observer into scalar comparison and kernel execution.
pub(crate) fn kernels<S: Tables, I, Words>(
    dictionaries: Words,
    kit: I,
) -> impl KernelsServicePort<S, Selection: ScalarSelectionServicePort + Clone + Send + Sync>
where
    I: Instruments,
    Words: InternServicePort,
{
    kernels_with_unary(dictionaries.clone(), kit.clone(), unary(kit, dictionaries))
}
/// Configure the complete worker around one selected unary binding.
pub(crate) fn kernels_with_unary<S: Tables>(
    dictionaries: impl InternServicePort,
    kit: impl Instruments,
    unary: impl UnaryBindingServicePort + Clone + Send + Sync,
) -> impl KernelsServicePort<S, Selection: ScalarSelectionServicePort + Clone + Send + Sync> {
    configured_kernels(
        operator_bindings::factory::new(kit.clone()),
        ops::compare::concepts::binding::factory::new(kit.clone(), dictionaries),
        kit.clone(),
        ops::kernels::concepts::selection_access::factory::new(kit.clone()),
        ops::kernels::concepts::select_uniqueness::factory::new(kit.clone()),
        execution_with_unary(kit, unary),
    )
}

/// Compose the native worker and the replay observer around the same policies.
pub(crate) fn configured_kernels<S: Tables, Ops>(
    items: Ops,
    binder: impl BindingServicePort,
    kit: impl Instruments,
    select: impl SelectionAccessServicePort,
    uniqueness: impl SelectUniquenessServicePort,
    policies: impl ExecutionPoliciesServicePort,
) -> impl KernelsServicePort<S, Selection: ScalarSelectionServicePort + Clone + Send + Sync>
where
    Ops: OperatorBindingsServicePort + Clone + Send + Sync,
{
    ryo_operators::kernels::factory::new(
        kit.clone(),
        ryo_operators::kernels::concepts::recipe_binding::factory::new(
            &ops::operator_catalog::factory::new(items, kit.clone()),
            ryo_operators::compare::factory::new(native_evaluation(&kit), kit.clone()),
            binder,
            kit.clone(),
            SelectionPolicies {
                planner: ops::operator_catalog::concepts::select_execution::factory::new(kit),
                access: select,
            },
            uniqueness,
        ),
        policies,
    )
}
