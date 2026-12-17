//! Bind the production recipes without a table execution adapter.

use super::graph;
use instrumentation::Instruments;
use ops::kernel_prepare::interface::KernelPrepareServicePort;
use ops::kernel_prepare::interface::OperatorShapeServicePort;
use ops::kernel_prepare::types::{CompileScopeId, PreparedStep};
use ops::kernels::concepts::recipe_binding::interface::RecipeBindingServicePort;
use ops::prepare::concepts::demands;
use ops::prepare::concepts::graph_binding;
use ops::prepare::concepts::prefix_anchors;
use ops::prepare::concepts::prefix_compilation;
use ops::prepare::concepts::prefix_compilation::interface::PrefixCompilationServicePort;
use ops::prepare::concepts::prefix_expand;
use ops::prepare::concepts::prefix_fields;
use ops::prepare::concepts::prefix_joins;
use ops::prepare::concepts::prefix_patterns;
use ops::prepare::concepts::prefix_predicates;
use ops::prepare::concepts::prefix_probes;
use ops::prepare::concepts::prefix_semijoins;
use ops::prepare::concepts::stop_meta;
use ops::prepare::concepts::subgraph;
use ryo_operators as ops;
use ryo_operators::kernels::types::SelectionPolicies;
use ryo_operators::operator_catalog::errors::OperatorFault;
use ryo_operators::operator_catalog::types::OperatorCall;
use ryo_operators::prepare::interface::PrepareServicePort;
use ryo_operators::prepare::types::PreparedProgram;
use ryo_operators::steps::types::PlanNodeId;
use ryo_relations::catalog::interface::CatalogServicePort;
use ryo_symbols::intern::interface::InternServicePort as SymbolIntern;
use ryo_symbols::intern::types::Dictionary;
use ryo_table::table::schema::Shape;
use ryo_table::table::types::CellWord;

/// Bind recipes without instantiating execution tables.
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
/// Assemble the operator preparation graph.
pub(crate) fn preparation(kit: impl Instruments) -> impl PrepareServicePort {
    let words = symbols(kit.clone());
    let catalog = ops::operator_catalog::factory::new(
        ops::operator_catalog::concepts::operator_bindings::factory::new(kit.clone()),
        kit.clone(),
    );
    let recipes = ops::kernels::concepts::recipe_binding::factory::new(
        &catalog,
        graph::compare(kit.clone()),
        ops::compare::concepts::binding::factory::new(kit.clone(), words.clone()),
        kit.clone(),
        SelectionPolicies {
            planner: ops::operator_catalog::concepts::select_execution::factory::new(kit.clone()),
            access: ops::kernels::concepts::selection_access::factory::new(kit.clone()),
        },
        ops::kernels::concepts::select_uniqueness::factory::new(kit.clone()),
    );
    planner(
        Recipes(recipes),
        words.clone(),
        graph::relations(kit.clone()),
        prefix_compiler(words, kit.clone()),
        kit,
    )
}
/// Select each prefix stage explicitly for the test worker.
pub(crate) fn prefix_compiler<I, W>(words: W, kit: I) -> impl PrefixCompilationServicePort + Sync
where
    I: Instruments,
    W: SymbolIntern,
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
/// Assemble preparation for tests and replay using the same worker instruments in every stage.
pub(crate) fn planner(
    kernels: impl KernelPrepareServicePort,
    dictionaries: impl SymbolIntern,
    catalog: impl CatalogServicePort + Sync,
    prefixes: impl PrefixCompilationServicePort + Sync,
    kit: impl Instruments,
) -> impl PrepareServicePort {
    ops::prepare::factory::new(
        graph_binding::factory::new(
            kernels,
            demands::factory::new(dictionaries, kit.clone()),
            catalog,
            kit.clone(),
        ),
        stop_meta::factory::new(kit.clone()),
        subgraph::factory::new(kit.clone()),
        prefixes,
        kit,
    )
}
/// Assemble the dictionary and its lookup history.
pub(crate) fn symbols(kit: impl Instruments) -> impl SymbolIntern {
    ryo_symbols::factory::new(
        kit.clone(),
        ryo_symbols::lookup::factory::new(kit.clone(), ryo_symbols::history::factory::new(kit)),
    )
}
