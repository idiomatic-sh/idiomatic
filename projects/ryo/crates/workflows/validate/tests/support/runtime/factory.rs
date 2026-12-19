//! Builders assembling real RyoQL and plan collaborators for `ryo_validate` integration tests and replays.

use instrumentation::Instruments;
use ryo_operators::operator_catalog::interface::OperatorCatalogServicePort;
use ryo_plan::expansion::concepts as ex;
use ryo_plan::expansion::interface::ExpansionParts;
use ryo_plan::lower::concepts as low;
use ryo_plan::lower::concepts::merge::interface::MergePasses;
use ryo_plan::lower::interface::{LowerServicePort, LowerStages};
use ryo_plan::lower::types::LowerParts;
use ryo_plan::partition::concepts as cut;
use ryo_plan::partition::interface::PartitionServicePort;
use ryo_plan::passes::concepts::{axis_marks, plan_expressions, reachability, select_marks};
use ryo_plan::typing::concepts as ty;
use ryo_plan::typing::interface::TypingServicePort;
use ryo_relations::catalog::interface::CatalogServicePort;
use ryo_ryoql::check::interface::CheckServicePort;
use ryo_ryoql::check::types::{CallBinding, CheckCatalogs, InputChecks, ModuleChecks};
use ryo_ryoql::query_tokens::types::QueryView;
use ryo_ryoql::ryo_ql_syntax::errors::QueryBundleError;
use ryo_ryoql::ryo_ql_syntax::schema::RyoQlQuery;

/// Parses standalone query text into a [`RyoQlQuery`].
///
/// # Errors
///
/// Returns [`QueryBundleError`] if the source fails bundle framing.
pub(crate) fn parse_query(source: &str) -> Result<RyoQlQuery, QueryBundleError> {
    RyoQlQuery::try_from(QueryView::from(source))
}

/// Assembles the relation catalog with its vocabularies.
fn relations<I>(kit: I) -> impl CatalogServicePort + Send + Sync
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

/// Assembles the operator catalog.
fn operators<I>(kit: I) -> impl OperatorCatalogServicePort + Send + Sync
where
    I: Instruments,
{
    ryo_operators::operator_catalog::factory::new(
        ryo_operators::operator_catalog::concepts::operator_bindings::factory::new(kit.clone()),
        kit,
    )
}

/// Assembles a production RyoQL front-check service wired with `kit`.
pub(crate) fn check_service<I>(kit: I) -> impl CheckServicePort
where
    I: Instruments,
{
    let grammar = ryo_ryoql::program_text::factory::new(
        ryo_ryoql::program_line::factory::new(
            ryo_ryoql::query_syntax::factory::new(
                ryo_ryoql::query_tokens::factory::new(kit.clone()),
                kit.clone(),
            ),
            ryo_ryoql::query_tokens::factory::new(kit.clone()),
            kit.clone(),
        ),
        ryo_ryoql::program::factory::new(kit.clone()),
        kit.clone(),
    );
    let reader = ryo_ryoql::ryo_ql_syntax::factory::new(grammar, kit.clone());
    ryo_ryoql::check::factory::new(
        reader,
        CheckCatalogs {
            catalog: relations(kit.clone()),
            operators: operators(kit.clone()),
            operation_shapes: ryo_ryoql::operation_shapes::factory::new(
                operators(kit.clone()),
                kit.clone(),
            ),
        },
        InputChecks {
            conditions: ryo_ryoql::kind_conditions::factory::new(kit.clone()),
            inputs: ryo_ryoql::observation_inputs::factory::new(kit.clone()),
            validation: ryo_ryoql::validation::factory::new(
                relations(kit.clone()),
                operators(kit.clone()),
                kit.clone(),
            ),
        },
        ModuleChecks {
            checking: ryo_ryoql::checking::factory::new(kit.clone()),
            expanding: ryo_ryoql::expanding::factory::new(kit.clone()),
            linking: ryo_ryoql::linking::factory::new(kit.clone()),
            rooting: ryo_ryoql::rooting::factory::new(operators(kit.clone()), kit.clone()),
        },
        CallBinding {
            binding: ryo_ryoql::fragment_binding::factory::new(kit.clone()),
            remapping: ryo_ryoql::remapping::factory::new(kit.clone()),
        },
        kit,
    )
}

/// Assembles the query typing service wired with `kit`.
fn build_typing<I>(kit: I) -> impl TypingServicePort
where
    I: Instruments,
{
    let session_kit = kit.clone();
    let sessions = ryo_plan::typing_sessions::factory::new(kit.clone(), move || {
        let checks = || ty::checks::factory::new(session_kit.clone());
        let resolve = || ty::resolve::factory::new(checks(), session_kit.clone());
        let condition_typing = ty::condition_typing::factory::new(checks(), session_kit.clone());
        let select =
            ty::select::factory::new(checks(), session_kit.clone(), resolve(), condition_typing);
        let graph = ty::graph::factory::new(checks(), resolve(), session_kit.clone());
        let grouping = ty::grouping::factory::new(checks(), resolve(), session_kit.clone());
        let pattern_typing =
            ty::pattern_typing::factory::new(checks(), resolve(), session_kit.clone());
        let reshape = ty::reshape::factory::new(checks(), resolve(), session_kit.clone());
        let ty_calls = ty::calls::factory::new(
            checks(),
            resolve(),
            session_kit.clone(),
            graph,
            grouping,
            pattern_typing,
            reshape,
        );
        ryo_plan::statement_typing::factory::new(
            resolve(),
            session_kit.clone(),
            select,
            ty_calls,
            checks(),
        )
    });
    let cat = relations(kit.clone());
    ryo_plan::factory::new(
        relations(kit.clone()),
        cat.description(),
        cat.terms(),
        sessions,
        kit,
    )
}

/// Assembles the partition analysis service wired with `kit`.
fn build_partition<I>(kit: I) -> impl PartitionServicePort
where
    I: Instruments,
{
    let columns = || cut::columns::factory::new(kit.clone());
    let anchors = || cut::anchors::factory::new(columns(), kit.clone());
    let subtree = || cut::subtree::factory::new(columns(), kit.clone());
    let classify = || cut::classify::factory::new(anchors(), columns(), subtree(), kit.clone());
    let locality =
        || cut::locality::factory::new(anchors(), columns(), kit.clone(), subtree(), classify());
    let origin = || cut::origin::factory::new(columns(), kit.clone());
    let partition_demand = cut::partition_demand::factory::new(columns(), kit.clone(), origin());
    let filters = cut::filters::factory::new(columns(), kit.clone());
    let crossings =
        cut::crossings::factory::new(anchors(), kit.clone(), partition_demand, columns(), filters);
    let (cols, loc, anch) = (columns(), locality(), anchors());
    ryo_plan::partition::factory::new(cols, kit, loc, anch, crossings)
}

/// Assembles a production plan lowering service wired with `kit`.
pub(crate) fn lower_service<I>(kit: I) -> impl LowerServicePort
where
    I: Instruments,
{
    let items = ryo_operators::scalar_selection::factory::new(kit.clone());
    let patterns = ryo_operators::compare::concepts::glob_pattern::factory::new(kit.clone());
    let globs =
        ryo_operators::compare::concepts::glob_matching::factory::new(kit.clone(), patterns);
    let scalar =
        ryo_operators::compare::concepts::scalar_evaluation::factory::new(kit.clone(), items);
    let compare = ryo_operators::compare::factory::new(
        ryo_operators::compare::concepts::evaluation_binding::factory::new(
            scalar,
            globs,
            kit.clone(),
        ),
        kit.clone(),
    );

    let normalization = ryo_plan::lower::concepts::canonical::factory::new(kit.clone());
    let split = || low::split::factory::new(ex::state::factory::new(kit.clone()), kit.clone());
    let merge = low::merge::factory::new(
        ex::state::factory::new(kit.clone()),
        MergePasses {
            bases: low::projection_bases::factory::new(relations(kit.clone()), kit.clone()),
            widening: low::cse::factory::new(kit.clone(), normalization.clone()),
            interner: low::step_intern::factory::new(kit.clone(), normalization.clone()),
            projections: low::unfold::factory::new(kit.clone(), normalization.clone()),
            split: split(),
        },
        operators(kit.clone()),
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
            relations: ex::relations::factory::new(relations(kit.clone()), kit.clone()),
            pack: ex::pack::factory::new(kit.clone(), scopes.clone()),
            fragments: fragments.clone(),
            conditions: conditions.clone(),
            joins: ex::join::factory::new(kit.clone(), conditions, fragments),
            scopes,
        },
        operators(kit.clone()),
        arguments,
        calls,
        kit.clone(),
    );

    let kind_check =
        ryo_plan::kind_check::factory::new(relations(kit.clone()), compare, kit.clone());
    let typing = build_typing(kit.clone());

    let expressions = || plan_expressions::factory::new(kit.clone());
    let analysis = || reachability::factory::new(kit.clone(), expressions());
    let axes = axis_marks::factory::new(kit.clone(), expressions(), analysis());
    let selects = select_marks::factory::new(kit.clone(), analysis());
    let passes = ryo_plan::passes::factory::new(kit.clone(), expressions(), axes, selects);
    let partition = build_partition(kit.clone());

    let columns = || cut::columns::factory::new(kit.clone());
    let anchors = || cut::anchors::factory::new(columns(), kit.clone());
    let subtree = || cut::subtree::factory::new(columns(), kit.clone());
    let classify = || cut::classify::factory::new(anchors(), columns(), subtree(), kit.clone());
    let locality =
        cut::locality::factory::new(anchors(), columns(), kit.clone(), subtree(), classify());
    let pushdown = cut::pushdown::factory::new(
        ex::state::factory::new(kit.clone()),
        columns(),
        cut::origin::factory::new(columns(), kit.clone()),
        kit.clone(),
        locality,
    );
    let stages = LowerStages {
        cut_filters: pushdown,
        reachability: split(),
        query_packs: low::judge::factory::new(kit.clone()),
        interner: low::step_intern::factory::new(kit.clone(), normalization),
        programs: ryo_operators::prepare::concepts::logical_program::factory::new(kit.clone()),
    };

    let parts = LowerParts {
        merge,
        expand,
        kind_check,
        typing,
        passes,
        partition,
    };
    ryo_plan::lower::factory::new(kit, parts, stages)
}
