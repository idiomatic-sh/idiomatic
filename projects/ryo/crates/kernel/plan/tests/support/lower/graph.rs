//! Compose the grammar and semantic checks with the caller-selected recorder.

use instrumentation::Instruments;
use instrumentation::Off;
use ops::compare::concepts::evaluation_binding::interface::EvaluationBindingServicePort;
use ops::kernel_prepare::interface::KernelPrepareServicePort;
use ops::kernel_prepare::interface::OperatorShapeServicePort;
use ops::kernel_prepare::types::PreparedStep;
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
use ops::scalar_bindings::interface::ScalarBindingsServicePort;
use ryo_operators as ops;
use ryo_operators::compare::interface::CompareServicePort;
use ryo_operators::kernels::types::SelectionPolicies;
use ryo_operators::operator_catalog::concepts::operator_bindings;
use ryo_operators::operator_catalog::errors::OperatorFault;
use ryo_operators::operator_catalog::interface::OperatorCatalogServicePort;
use ryo_operators::operator_catalog::types::OperatorCall;
use ryo_operators::prepare::concepts::logical_program::interface::LogicalProgramServicePort;
use ryo_operators::prepare::interface::PrepareServicePort;
use ryo_operators::prepare::types::PreparedProgram;
use ryo_operators::scalar_selection;
use ryo_operators::scalar_selection::interface::ScalarSelectionServicePort;
use ryo_operators::steps::types::PlanNodeId;
use ryo_plan::arguments::interface::ArgumentsServicePort;
use ryo_plan::deduplication::interface::DeduplicationServicePort;
use ryo_plan::expansion::concepts as ex;
use ryo_plan::expansion::interface::ExpansionParts;
use ryo_plan::expansion::interface::ExpansionServicePort;
use ryo_plan::kind_check::interface::KindCheckServicePort;
use ryo_plan::lower::concepts as low;
use ryo_plan::lower::concepts::canonical::interface::CanonicalServicePort;
use ryo_plan::lower::concepts::intern::interface::InternServicePort;
use ryo_plan::lower::concepts::judge::interface::JudgeServicePort;
use ryo_plan::lower::concepts::merge::interface::MergePasses;
use ryo_plan::lower::concepts::merge::interface::MergeServicePort;
use ryo_plan::lower::concepts::split::interface::SplitServicePort;
use ryo_plan::lower::interface::LowerServicePort;
use ryo_plan::lower::interface::LowerStages;
use ryo_plan::lower::types::LowerParts;
use ryo_plan::operators::interface::OperatorsServicePort;
use ryo_plan::partition::concepts as cut;
use ryo_plan::partition::concepts::anchors::interface::AnchorsServicePort;
use ryo_plan::partition::concepts::classify::interface::ClassifyServicePort;
use ryo_plan::partition::concepts::columns::interface::ColumnsServicePort;
use ryo_plan::partition::concepts::crossings::interface::CrossingsServicePort;
use ryo_plan::partition::concepts::filters::interface::FiltersServicePort;
use ryo_plan::partition::concepts::locality::interface::LocalityServicePort;
use ryo_plan::partition::concepts::origin::interface::OriginServicePort;
use ryo_plan::partition::concepts::partition_demand::interface::PartitionDemandServicePort;
use ryo_plan::partition::concepts::pushdown::interface::PushdownServicePort;
use ryo_plan::partition::concepts::subtree::interface::SubtreeServicePort;
use ryo_plan::partition::interface::PartitionServicePort;
use ryo_plan::passes::interface::PassesServicePort;
use ryo_plan::typing::concepts as ty;
use ryo_plan::typing::concepts::calls::interface::CallsServicePort;
use ryo_plan::typing::concepts::checks::interface::ChecksServicePort;
use ryo_plan::typing::concepts::condition_typing::interface::ConditionTypingServicePort;
use ryo_plan::typing::concepts::graph::interface::GraphServicePort;
use ryo_plan::typing::concepts::grouping::interface::GroupingServicePort;
use ryo_plan::typing::concepts::pattern_typing::interface::PatternTypingServicePort;
use ryo_plan::typing::concepts::reshape::interface::ReshapeServicePort;
use ryo_plan::typing::concepts::resolve::interface::ResolveServicePort;
use ryo_plan::typing::concepts::select::interface::SelectServicePort;
use ryo_plan::typing::concepts::statement_typing::interface::StatementTypingServicePort;
use ryo_plan::typing::interface::TypingServicePort;
use ryo_plan::typing_sessions::interface::TypingSessionsServicePort;
use ryo_relations::catalog::interface::CatalogServicePort;
use ryo_relations::terms::collections::vocabularies;
use ryo_ryoql::check::interface::CheckServicePort;
use ryo_ryoql::check::types::CallBinding;
use ryo_ryoql::check::types::CheckCatalogs;
use ryo_ryoql::check::types::InputChecks;
use ryo_ryoql::check::types::ModuleChecks;
use ryo_ryoql::expanding::interface::ExpandingServicePort;
use ryo_ryoql::program_text::interface::ProgramTextServicePort;
use ryo_ryoql::ryo_ql_syntax::interface::RyoQlSyntaxServicePort;
use ryo_symbols::intern::interface::InternServicePort as SymbolIntern;
use ryo_symbols::intern::types::Dictionary;
use ryo_table::table::schema::Shape;
use ryo_table::table::types::CellWord;

/// Assemble the root and fragment grammar.
pub(crate) fn grammar<I>(kit: I) -> impl ProgramTextServicePort
where
    I: Instruments,
{
    ryo_ryoql::program_text::factory::new(
        ryo_ryoql::program_line::factory::new(
            ryo_ryoql::query_syntax::factory::new(
                ryo_ryoql::query_tokens::factory::new(kit.clone()),
                kit.clone(),
            ),
            ryo_ryoql::query_tokens::factory::new(kit.clone()),
            kit.clone(),
        ),
        ryo_ryoql::program::factory::new(kit.clone()),
        kit,
    )
}
/// Assemble the relation catalog with its vocabulary.
pub(crate) fn relations<I>(kit: I) -> impl CatalogServicePort + Send + Sync
where
    I: Instruments,
{
    let description = ryo_relations::description::factory::new(kit.clone());
    let terms = ryo_relations::terms::factory::new(
        kit.clone(),
        ryo_relations::terms::collections::vocabularies::declaration_kind::factory::new(
            kit.clone(),
        ),
        ryo_relations::terms::collections::vocabularies::parameter_kind::factory::new(kit.clone()),
        ryo_relations::terms::collections::vocabularies::value_kind::factory::new(kit.clone()),
        ryo_relations::terms::collections::vocabularies::mapping_kind::factory::new(kit.clone()),
        ryo_relations::terms::collections::vocabularies::dependency_kind::factory::new(kit.clone()),
        ryo_relations::terms::collections::vocabularies::dependency_origin::factory::new(
            kit.clone(),
        ),
    );
    let cells = ryo_relations::cells::factory::new(kit.clone());
    let writer = ryo_relations::row_writer::factory::new(kit.clone());
    let form = ryo_relations::form::factory::new(cells.clone(), writer.clone(), kit.clone());
    ryo_relations::factory::new(description, terms, cells, writer, form, kit)
}
/// Look up registered operations.
pub(crate) fn operators<I>(kit: I) -> impl OperatorCatalogServicePort + Send + Sync
where
    I: Instruments,
{
    ryo_operators::operator_catalog::factory::new(
        ryo_operators::operator_catalog::concepts::operator_bindings::factory::new(kit.clone()),
        kit,
    )
}
/// Assemble expansion with the selected root and fragment checks.
pub(crate) fn expanding<I>(kit: I) -> impl ExpandingServicePort
where
    I: Instruments,
{
    ryo_ryoql::expanding::factory::new(kit)
}
/// Build a checker using the selected instruments throughout.
pub(crate) fn checker<I>(kit: I) -> impl CheckServicePort
where
    I: Instruments,
{
    ryo_ryoql::check::factory::new(
        reader(kit.clone()),
        CheckCatalogs {
            catalog: relations(kit.clone()),
            operators: operators(kit.clone()),
            operation_shapes: ryo_ryoql::operation_shapes::factory::new(
                operators(kit.clone()),
                kit.clone(),
            ),
        },
        InputChecks {
            conditions: ryo_ryoql::conditions::factory::new(kit.clone()),
            inputs: ryo_ryoql::observation_inputs::factory::new(kit.clone()),
            validation: ryo_ryoql::validation::factory::new(
                relations(kit.clone()),
                operators(kit.clone()),
                kit.clone(),
            ),
        },
        ModuleChecks {
            checking: ryo_ryoql::checking::factory::new(kit.clone()),
            expanding: expanding(kit.clone()),
            linking: ryo_ryoql::linking::factory::new(kit.clone()),
            rooting: ryo_ryoql::rooting::factory::new(operators(kit.clone()), kit.clone()),
        },
        CallBinding {
            binding: ryo_ryoql::binding::factory::new(kit.clone()),
            remapping: ryo_ryoql::remapping::factory::new(kit.clone()),
        },
        kit,
    )
}

/// Read documents through the selected grammar.
pub(crate) fn reader(kit: impl Instruments) -> impl RyoQlSyntaxServicePort {
    ryo_ryoql::ryo_ql_syntax::factory::new(grammar(kit.clone()), kit)
}

pub(crate) fn compare(
    kit: impl Instruments,
) -> impl CompareServicePort
+ Send
+ Sync
+ Clone
+ EvaluationBindingServicePort
+ ScalarBindingsServicePort<Selection: ScalarSelectionServicePort + Clone + Send + Sync> {
    let items = ryo_operators::scalar_selection::factory::new(kit.clone());
    let patterns = ryo_operators::compare::concepts::glob_pattern::factory::new(kit.clone());
    let globs =
        ryo_operators::compare::concepts::glob_matching::factory::new(kit.clone(), patterns);
    let scalar =
        ryo_operators::compare::concepts::scalar_evaluation::factory::new(kit.clone(), items);
    ryo_operators::compare::factory::new(
        ryo_operators::compare::concepts::evaluation_binding::factory::new(
            scalar,
            globs,
            kit.clone(),
        ),
        kit,
    )
}
pub(crate) fn calls(kit: impl Instruments) -> impl CallsServicePort {
    ty::calls::factory::new(
        checks(kit.clone()),
        resolve(kit.clone()),
        kit.clone(),
        graph(kit.clone()),
        grouping(kit.clone()),
        pattern_typing(kit.clone()),
        reshape(kit.clone()),
    )
}
pub(crate) fn checks(kit: impl Instruments) -> impl ChecksServicePort {
    ty::checks::factory::new(kit.clone())
}
pub(crate) fn condition_typing(kit: impl Instruments) -> impl ConditionTypingServicePort {
    ty::condition_typing::factory::new(checks(kit.clone()), kit.clone())
}
pub(crate) fn graph(kit: impl Instruments) -> impl GraphServicePort {
    ty::graph::factory::new(checks(kit.clone()), resolve(kit.clone()), kit.clone())
}
pub(crate) fn grouping(kit: impl Instruments) -> impl GroupingServicePort {
    ty::grouping::factory::new(checks(kit.clone()), resolve(kit.clone()), kit.clone())
}
pub(crate) fn pattern_typing(kit: impl Instruments) -> impl PatternTypingServicePort {
    ty::pattern_typing::factory::new(checks(kit.clone()), resolve(kit.clone()), kit.clone())
}
pub(crate) fn reshape(kit: impl Instruments) -> impl ReshapeServicePort {
    ty::reshape::factory::new(checks(kit.clone()), resolve(kit.clone()), kit.clone())
}
pub(crate) fn resolve(kit: impl Instruments) -> impl ResolveServicePort {
    ty::resolve::factory::new(checks(kit.clone()), kit.clone())
}
pub(crate) fn select(kit: impl Instruments) -> impl SelectServicePort {
    ty::select::factory::new(
        checks(kit.clone()),
        kit.clone(),
        resolve(kit.clone()),
        condition_typing(kit.clone()),
    )
}
pub(crate) fn statement_typing(kit: impl Instruments) -> impl StatementTypingServicePort {
    ty::statement_typing::factory::new(
        resolve(kit.clone()),
        kit.clone(),
        select(kit.clone()),
        calls(kit.clone()),
        checks(kit.clone()),
    )
}
pub(crate) fn anchors(kit: impl Instruments) -> impl AnchorsServicePort {
    cut::anchors::factory::new(columns(kit.clone()), kit.clone())
}
pub(crate) fn classify(kit: impl Instruments) -> impl ClassifyServicePort {
    cut::classify::factory::new(
        anchors(kit.clone()),
        columns(kit.clone()),
        subtree(kit.clone()),
        kit.clone(),
    )
}
pub(crate) fn columns(kit: impl Instruments) -> impl ColumnsServicePort {
    cut::columns::factory::new(kit.clone())
}
pub(crate) fn crossings(kit: impl Instruments) -> impl CrossingsServicePort {
    cut::crossings::factory::new(
        anchors(kit.clone()),
        kit.clone(),
        partition_demand(kit.clone()),
        columns(kit.clone()),
        filters(kit.clone()),
    )
}
pub(crate) fn filters(kit: impl Instruments) -> impl FiltersServicePort {
    cut::filters::factory::new(columns(kit.clone()), kit.clone())
}
pub(crate) fn locality(kit: impl Instruments) -> impl LocalityServicePort {
    cut::locality::factory::new(
        anchors(kit.clone()),
        columns(kit.clone()),
        kit.clone(),
        subtree(kit.clone()),
        classify(kit.clone()),
    )
}
pub(crate) fn origin(kit: impl Instruments) -> impl OriginServicePort {
    cut::origin::factory::new(columns(kit.clone()), kit.clone())
}
pub(crate) fn partition_demand(kit: impl Instruments) -> impl PartitionDemandServicePort {
    cut::partition_demand::factory::new(columns(kit.clone()), kit.clone(), origin(kit.clone()))
}
pub(crate) fn pushdown(kit: impl Instruments) -> impl PushdownServicePort {
    cut::pushdown::factory::new(
        ex::state::factory::new(kit.clone()),
        columns(kit.clone()),
        origin(kit.clone()),
        kit.clone(),
        locality(kit.clone()),
    )
}
pub(crate) fn subtree(kit: impl Instruments) -> impl SubtreeServicePort {
    cut::subtree::factory::new(columns(kit.clone()), kit.clone())
}

pub(crate) fn sessions<I: Instruments>(kit: I) -> impl TypingSessionsServicePort<Instruments = I> {
    ryo_plan::typing_sessions::factory::new(kit, statement_typing)
}
pub(crate) fn typing<I: Instruments>(
    catalog: impl CatalogServicePort + Send + Sync,
    sessions: impl TypingSessionsServicePort<Instruments = I>,
) -> impl TypingServicePort {
    let description = catalog.description();
    let terms = catalog.terms();
    let kit = sessions.instruments().clone();
    ryo_plan::typing::factory::new(catalog, description, terms, sessions, kit)
}
pub(crate) fn partition(kit: impl Instruments) -> impl PartitionServicePort {
    ryo_plan::partition::factory::new(
        columns(kit.clone()),
        kit.clone(),
        locality(kit.clone()),
        anchors(kit.clone()),
        crossings(kit),
    )
}
pub(crate) fn passes(kit: impl Instruments) -> impl PassesServicePort {
    use ryo_plan::passes::concepts::{axis_marks, plan_expressions, reachability, select_marks};

    let expressions = plan_expressions::factory::new(kit.clone());
    let analysis = reachability::factory::new(kit.clone(), expressions.clone());
    let axes = axis_marks::factory::new(kit.clone(), expressions.clone(), analysis.clone());
    let selects = select_marks::factory::new(kit.clone(), analysis);
    ryo_plan::passes::factory::new(kit, expressions, axes, selects)
}
pub(crate) fn operator_calls(
    arguments: impl ArgumentsServicePort + Clone,
    kit: impl Instruments,
) -> impl OperatorsServicePort {
    let parsers = ryo_plan::parsers::factory::new(arguments.clone(), kit.clone());
    let text = ryo_plan::text_ops::factory::new(arguments.clone(), parsers.clone(), kit.clone());
    ryo_plan::operators::factory::new(arguments, parsers, text, kit)
}
pub(crate) fn expansion(
    catalog: impl CatalogServicePort + Send + Sync,
    operators: impl OperatorCatalogServicePort + Send + Sync,
    kit: impl Instruments,
) -> impl ExpansionServicePort {
    let arguments = ryo_plan::arguments::factory::new(kit.clone());
    let calls = operator_calls(arguments.clone(), kit.clone());
    expand(catalog, operators, arguments, calls, kit)
}
pub(crate) fn expand(
    catalog: impl CatalogServicePort + Send + Sync,
    operators: impl OperatorCatalogServicePort + Send + Sync,
    arguments: impl DeduplicationServicePort,
    calls: impl OperatorsServicePort,
    kit: impl Instruments,
) -> impl ExpansionServicePort {
    let conditions = ex::select_conditions::factory::new(kit.clone());
    let scopes = ex::state::factory::new(kit.clone());
    let fragments =
        ex::fragment_statements::factory::new(kit.clone(), conditions.clone(), scopes.clone());
    let parts = ExpansionParts {
        relations: ex::relations::factory::new(catalog, kit.clone()),
        pack: ex::pack::factory::new(kit.clone(), scopes.clone()),
        fragments: fragments.clone(),
        conditions: conditions.clone(),
        joins: ex::join::factory::new(kit.clone(), conditions, fragments),
        scopes,
    };
    ryo_plan::expansion::factory::new(parts, operators, arguments, calls, kit)
}
pub(crate) fn split(kit: impl Instruments) -> impl SplitServicePort + Send + Sync {
    low::split::factory::new(ex::state::factory::new(kit.clone()), kit)
}
pub(crate) fn merge(
    catalog: impl CatalogServicePort + Send + Sync,
    operators: impl OperatorCatalogServicePort + Send + Sync,
    kit: impl Instruments,
    normalization: impl CanonicalServicePort + Clone + Send + Sync,
) -> impl MergeServicePort + Send + Sync {
    low::merge::factory::new(
        ex::state::factory::new(kit.clone()),
        MergePasses {
            bases: low::bases::factory::new(catalog, kit.clone()),
            widening: low::cse::factory::new(kit.clone(), normalization.clone()),
            interner: low::intern::factory::new(kit.clone(), normalization.clone()),
            projections: low::unfold::factory::new(kit.clone(), normalization.clone()),
            split: split(kit.clone()),
        },
        operators,
        kit,
        normalization,
    )
}
pub(crate) fn stages(
    kit: impl Instruments,
    normalization: impl CanonicalServicePort + Send + Sync,
) -> LowerStages<
    impl PushdownServicePort,
    impl SplitServicePort + Send + Sync,
    impl JudgeServicePort + Send + Sync,
    impl InternServicePort + Send + Sync,
    impl LogicalProgramServicePort + Send + Sync,
> {
    LowerStages {
        cut_filters: pushdown(kit.clone()),
        reachability: split(kit.clone()),
        query_packs: low::judge::factory::new(kit.clone()),
        interner: low::intern::factory::new(kit.clone(), normalization),
        programs: ryo_operators::prepare::concepts::logical_program::factory::new(kit),
    }
}
pub(crate) fn lower_parts<P: PassesServicePort, R: PartitionServicePort>(
    kit: impl Instruments,
    merge: impl MergeServicePort + Send + Sync,
    passes: P,
    partition: R,
) -> LowerParts<
    impl MergeServicePort + Send + Sync,
    impl ExpansionServicePort,
    impl KindCheckServicePort,
    impl TypingServicePort,
    P,
    R,
> {
    LowerParts {
        merge,
        expand: expansion(relations(Off), operators(Off), kit.clone()),
        kind_check: ryo_plan::kind_check::factory::new(relations(Off), compare(Off), kit.clone()),
        typing: typing(relations(kit.clone()), sessions(kit)),
        passes,
        partition,
    }
}
pub(crate) fn lower_with(
    kit: impl Instruments,
    normalization: impl CanonicalServicePort + Send + Sync + Clone,
    passes: impl PassesServicePort,
    partition: impl PartitionServicePort,
) -> impl LowerServicePort {
    let merge = merge(
        relations(Off),
        operators(Off),
        kit.clone(),
        normalization.clone(),
    );
    let parts = lower_parts(kit.clone(), merge, passes, partition);
    ryo_plan::factory::new(kit.clone(), parts, stages(kit, normalization))
}

#[derive(Clone)]
struct Recipes<R>(R);
impl<R: RecipeBindingServicePort> OperatorShapeServicePort<OperatorCall> for Recipes<R> {
    fn shape_of(&self, call: &OperatorCall, inputs: &[&Shape]) -> Result<Shape, OperatorFault> {
        self.0.shape_of(call, inputs)
    }
}
impl<R: RecipeBindingServicePort> KernelPrepareServicePort for Recipes<R> {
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
pub(crate) fn preparation(kit: impl Instruments) -> impl PrepareServicePort {
    let words = symbols(kit.clone());
    let catalog = ops::operator_catalog::factory::new(
        ops::operator_catalog::concepts::operator_bindings::factory::new(kit.clone()),
        kit.clone(),
    );
    let recipes = ops::kernels::concepts::recipe_binding::factory::new(
        &catalog,
        compare(kit.clone()),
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
        relations(kit.clone()),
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
pub(crate) fn symbols(kit: impl Instruments) -> impl SymbolIntern {
    ryo_symbols::factory::new(
        kit.clone(),
        ryo_symbols::lookup::factory::new(kit.clone(), ryo_symbols::history::factory::new(kit)),
    )
}
