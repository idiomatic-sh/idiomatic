//! RyoQL parsing, planning, preparation, snapshot, and program loading factories for tests and replays.
use super::catalog;
use instrumentation::Instruments;
use ryo_operators as ops;
use ryo_operators::kernel_prepare::interface::{
    KernelPrepareServicePort, OperatorShapeServicePort,
};
use ryo_operators::kernel_prepare::types::{CompileScopeId, PreparedStep};
use ryo_operators::kernels::concepts::recipe_binding::interface::RecipeBindingServicePort;
use ryo_operators::kernels::types::SelectionPolicies;
use ryo_operators::operator_catalog::concepts::operator_bindings;
use ryo_operators::operator_catalog::errors::OperatorFault;
use ryo_operators::operator_catalog::types::OperatorCall;
use ryo_operators::prepare::concepts::prefix_compilation::interface::PrefixCompilationServicePort;
use ryo_operators::prepare::concepts::{
    demands, graph_binding, logical_program, prefix_anchors, prefix_compilation, prefix_expand,
    prefix_fields, prefix_joins, prefix_pattern_snapshot, prefix_patterns, prefix_predicates,
    prefix_probes, prefix_semijoins, prefix_snapshot, step_snapshot, stop_meta, subgraph,
};
use ryo_operators::prepare::interface::PrepareServicePort;
use ryo_operators::prepare::types::PreparedProgram;
use ryo_operators::snapshot::interface::SnapshotServicePort;
use ryo_operators::steps::types::PlanNodeId;
use ryo_plan::expansion::concepts as ex;
use ryo_plan::expansion::interface::ExpansionParts;
use ryo_plan::lower::concepts as low;
use ryo_plan::lower::concepts::merge::interface::MergePasses;
use ryo_plan::lower::interface::{LowerServicePort, LowerStages};
use ryo_plan::lower::types::LowerParts;
use ryo_plan::partition::concepts as cut;
use ryo_plan::partition::concepts::pushdown::interface::PushdownServicePort;
use ryo_plan::partition::interface::PartitionServicePort;
use ryo_plan::passes::concepts::{axis_marks, plan_expressions, reachability, select_marks};
use ryo_plan::statement_typing::interface::StatementTypingServicePort;
use ryo_plan::typing::concepts as ty;
use ryo_relations::catalog::interface::CatalogServicePort as _;
use ryo_symbols::intern::interface::InternServicePort;
use ryo_symbols::intern::types::Dictionary;
use ryo_table::table::schema::Shape;
use ryo_table::table::types::CellWord;

/// Adapter bridging [`RecipeBindingServicePort`] to the operator preparation ports.
#[derive(Clone)]
struct Recipes<R>(R);

impl<R: RecipeBindingServicePort> OperatorShapeServicePort<OperatorCall> for Recipes<R> {
    fn shape_of(&self, call: &OperatorCall, inputs: &[&Shape]) -> Result<Shape, OperatorFault> {
        self.0.shape_of(call, inputs)
    }
}

impl<R: RecipeBindingServicePort> KernelPrepareServicePort for Recipes<R> {
    fn begin_compile_scope(&self) -> CompileScopeId {
        self.0.begin_compile_scope()
    }
    fn end_compile_scope(&self, scope: CompileScopeId) {
        self.0.end_compile_scope(scope);
    }
    fn prepare(
        &self,
        program: &PreparedProgram,
        node: PlanNodeId,
        inputs: &[&Shape],
        kind_words: &[CellWord],
        symbols: &mut Dictionary,
    ) -> Result<PreparedStep, OperatorFault> {
        self.0.bind(program, node, inputs, kind_words, symbols)
    }
}

/// Assembles the syntax-prefix compiler bound to `words` and `kit`.
fn prefix_compiler<I, W>(words: W, kit: I) -> impl PrefixCompilationServicePort + Sync
where
    I: Instruments,
    W: InternServicePort,
{
    let fields = prefix_fields::factory::new(kit.clone());
    let predicates = prefix_predicates::factory::new(kit.clone());
    let patterns = prefix_patterns::factory::new(
        kit.clone(),
        words.clone(),
        predicates.clone(),
        fields.clone(),
    );
    let anchors = prefix_anchors::factory::new(kit.clone(), fields);
    let probes = prefix_probes::factory::new(kit.clone());
    let semijoins = prefix_semijoins::factory::new(kit.clone(), patterns.clone(), probes.clone());
    let joins = prefix_joins::factory::new(kit.clone(), patterns.clone(), semijoins.clone());
    let expand = prefix_expand::factory::new(kit.clone(), words, predicates, anchors.clone());
    prefix_compilation::factory::new(kit, patterns, anchors, probes, semijoins, joins, expand)
}

/// Assembles the operator preparation service bound to `words` and `kit`.
pub(crate) fn prepare<I>(words: impl InternServicePort, kit: I) -> impl PrepareServicePort
where
    I: Instruments,
{
    let op_cat = ops::operator_catalog::factory::new(
        operator_bindings::factory::new(kit.clone()),
        kit.clone(),
    );
    let recipes = ops::kernels::concepts::recipe_binding::factory::new(
        &op_cat,
        catalog::compare(kit.clone()),
        ops::compare::concepts::binding::factory::new(kit.clone(), words.clone()),
        kit.clone(),
        SelectionPolicies {
            planner: ops::operator_catalog::concepts::select_execution::factory::new(kit.clone()),
            access: ops::kernels::concepts::selection_access::factory::new(kit.clone()),
        },
        ops::kernels::concepts::select_uniqueness::factory::new(kit.clone()),
    );
    ops::prepare::factory::new(
        graph_binding::factory::new(
            Recipes(recipes),
            demands::factory::new(words.clone(), kit.clone()),
            catalog::catalog(kit.clone()),
            kit.clone(),
        ),
        stop_meta::factory::new(kit.clone()),
        subgraph::factory::new(kit.clone()),
        prefix_compiler(words, kit.clone()),
        kit,
    )
}

/// Assembles the prepared-plan snapshot codec bound to `kit`.
pub(crate) fn plan_snapshots<I>(kit: I) -> impl SnapshotServicePort + Clone + Send + Sync
where
    I: Instruments,
{
    let steps = step_snapshot::factory::new(kit.clone());
    let patterns = prefix_pattern_snapshot::factory::new(kit.clone());
    let prefixes = prefix_snapshot::factory::new(steps.clone(), patterns, kit.clone());
    ops::snapshot::factory::new(steps, prefixes, kit)
}

/// Assembles statement typing bound to `kit`.
fn statement_typing<I>(kit: I) -> impl StatementTypingServicePort
where
    I: Instruments,
{
    let checks = || ty::checks::factory::new(kit.clone());
    let resolve = || ty::resolve::factory::new(checks(), kit.clone());
    let cond = ty::condition_typing::factory::new(checks(), kit.clone());
    let select = ty::select::factory::new(checks(), kit.clone(), resolve(), cond);
    let calls = ty::calls::factory::new(
        checks(),
        resolve(),
        kit.clone(),
        ty::graph::factory::new(checks(), resolve(), kit.clone()),
        ty::grouping::factory::new(checks(), resolve(), kit.clone()),
        ty::pattern_typing::factory::new(checks(), resolve(), kit.clone()),
        ty::reshape::factory::new(checks(), resolve(), kit.clone()),
    );
    let resolved = resolve();
    let checked = checks();
    ryo_plan::statement_typing::factory::new(resolved, kit, select, calls, checked)
}

/// Assembles partition analysis bound to `kit`.
fn partition<I>(kit: I) -> impl PartitionServicePort
where
    I: Instruments,
{
    let cols = || cut::columns::factory::new(kit.clone());
    let anchors = || cut::anchors::factory::new(cols(), kit.clone());
    let subtree = || cut::subtree::factory::new(cols(), kit.clone());
    let classify = cut::classify::factory::new(anchors(), cols(), subtree(), kit.clone());
    let locality = cut::locality::factory::new(anchors(), cols(), kit.clone(), subtree(), classify);
    let origin = cut::origin::factory::new(cols(), kit.clone());
    let demand = cut::partition_demand::factory::new(cols(), kit.clone(), origin);
    let filters = cut::filters::factory::new(cols(), kit.clone());
    let crossings = cut::crossings::factory::new(anchors(), kit.clone(), demand, cols(), filters);
    let col_svc = cols();
    let anchor_svc = anchors();
    ryo_plan::partition::factory::new(col_svc, kit, locality, anchor_svc, crossings)
}

/// Assembles cut-filter pushdown bound to `kit`.
fn pushdown<I>(kit: I) -> impl PushdownServicePort
where
    I: Instruments,
{
    let cols = || cut::columns::factory::new(kit.clone());
    let anchors = || cut::anchors::factory::new(cols(), kit.clone());
    let subtree = || cut::subtree::factory::new(cols(), kit.clone());
    let classify = cut::classify::factory::new(anchors(), cols(), subtree(), kit.clone());
    let locality = cut::locality::factory::new(anchors(), cols(), kit.clone(), subtree(), classify);
    let origin = cut::origin::factory::new(cols(), kit.clone());
    cut::pushdown::factory::new(
        ex::state::factory::new(kit.clone()),
        cols(),
        origin,
        kit,
        locality,
    )
}

/// Assembles the full plan lowering service bound to `kit`.
pub(crate) fn lower<I>(kit: I) -> impl LowerServicePort
where
    I: Instruments,
{
    let normalization = low::canonical::factory::new(kit.clone());
    let split = || low::split::factory::new(ex::state::factory::new(kit.clone()), kit.clone());
    let merge = low::merge::factory::new(
        ex::state::factory::new(kit.clone()),
        MergePasses {
            bases: low::projection_bases::factory::new(catalog::catalog(kit.clone()), kit.clone()),
            widening: low::cse::factory::new(kit.clone(), normalization.clone()),
            interner: low::step_intern::factory::new(kit.clone(), normalization.clone()),
            projections: low::unfold::factory::new(kit.clone(), normalization.clone()),
            split: split(),
        },
        catalog::operators(kit.clone()),
        kit.clone(),
        normalization.clone(),
    );
    let arguments = ryo_plan::arguments::factory::new(kit.clone());
    let parsers = ryo_plan::parsers::factory::new(arguments.clone(), kit.clone());
    let text = ryo_plan::text_ops::factory::new(arguments.clone(), parsers.clone(), kit.clone());
    let calls = ryo_plan::operators::factory::new(arguments.clone(), parsers, text, kit.clone());
    let conditions = ex::select_conditions::factory::new(kit.clone());
    let scopes = ex::state::factory::new(kit.clone());
    let fragments =
        ex::fragment_statements::factory::new(kit.clone(), conditions.clone(), scopes.clone());
    let expand = ryo_plan::expansion::factory::new(
        ExpansionParts {
            relations: ex::relations::factory::new(catalog::catalog(kit.clone()), kit.clone()),
            pack: ex::pack::factory::new(kit.clone(), scopes.clone()),
            fragments: fragments.clone(),
            conditions: conditions.clone(),
            joins: ex::join::factory::new(kit.clone(), conditions, fragments),
            scopes,
        },
        catalog::operators(kit.clone()),
        arguments,
        calls,
        kit.clone(),
    );
    let sessions_kit = kit.clone();
    let sessions = ryo_plan::typing_sessions::factory::new(kit.clone(), move || {
        statement_typing(sessions_kit.clone())
    });
    let cat_for_typing = catalog::catalog(kit.clone());
    let desc_for_typing = cat_for_typing.description();
    let terms_for_typing = cat_for_typing.terms();
    let typing = ryo_plan::factory::new(
        cat_for_typing,
        desc_for_typing,
        terms_for_typing,
        sessions,
        kit.clone(),
    );
    let expressions = plan_expressions::factory::new(kit.clone());
    let analysis = reachability::factory::new(kit.clone(), expressions.clone());
    let axes = axis_marks::factory::new(kit.clone(), expressions.clone(), analysis.clone());
    let selects = select_marks::factory::new(kit.clone(), analysis);
    let passes = ryo_plan::passes::factory::new(kit.clone(), expressions, axes, selects);
    let parts = LowerParts {
        merge,
        expand,
        kind_check: ryo_plan::kind_check::factory::new(
            catalog::catalog(kit.clone()),
            catalog::compare(kit.clone()),
            kit.clone(),
        ),
        typing,
        passes,
        partition: partition(kit.clone()),
    };
    let stages = LowerStages {
        cut_filters: pushdown(kit.clone()),
        reachability: split(),
        query_packs: low::judge::factory::new(kit.clone()),
        interner: low::step_intern::factory::new(kit.clone(), normalization),
        programs: logical_program::factory::new(kit.clone()),
    };
    ryo_plan::lower::factory::new(kit, parts, stages)
}
