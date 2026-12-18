//! Compose the grammar and semantic checks with the caller-selected recorder.
use instrumentation::Instruments;
use ryo_operators::operator_catalog::interface::OperatorCatalogServicePort;
use ryo_relations::catalog::interface::CatalogServicePort;
use ryo_ryoql::check::interface::CheckServicePort;
use ryo_ryoql::check::types::{CallBinding, CheckCatalogs, InputChecks, ModuleChecks};
use ryo_ryoql::expanding::interface::ExpandingServicePort;
use ryo_ryoql::program_text::interface::ProgramTextServicePort;
use ryo_ryoql::ryo_ql_syntax::interface::RyoQlSyntaxServicePort;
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
pub(crate) fn expansion<I>(kit: I) -> impl ExpandingServicePort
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
            expanding: expansion(kit.clone()),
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

/// Read documents through the selected grammar.
pub(crate) fn reader(kit: impl Instruments) -> impl RyoQlSyntaxServicePort {
    ryo_ryoql::ryo_ql_syntax::factory::new(grammar(kit.clone()), kit)
}
