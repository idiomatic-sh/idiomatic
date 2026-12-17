//! Compose the grammar and semantic checks with the caller-selected recorder.
use instrumentation::{Instruments, Off};
use ryo_operators::operator_catalog::interface::OperatorCatalogServicePort;
use ryo_relations::catalog::interface::CatalogServicePort;
use ryo_ryoql::check::interface::CheckServicePort;
use ryo_ryoql::expanding::interface::ExpandingServicePort;
use ryo_ryoql::program_text::interface::ProgramTextServicePort;
use ryo_ryoql::ryo_ql_syntax::interface::RyoQlSyntaxServicePort;
pub(crate) fn grammar<I: Instruments>(kit: I) -> impl ProgramTextServicePort {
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
pub(crate) fn relations<I: Instruments>(kit: I) -> impl CatalogServicePort + Send + Sync {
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
    ryo_relations::factory::new(description, terms, cells, writer, form, kit.clone())
}
pub(crate) fn operators<I: Instruments>(kit: I) -> impl OperatorCatalogServicePort + Send + Sync {
    ryo_operators::operator_catalog::factory::new(
        ryo_operators::operator_catalog::concepts::operator_bindings::factory::new(kit.clone()),
        kit,
    )
}
pub(crate) fn expansion<I: Instruments>(kit: I) -> impl ExpandingServicePort {
    ryo_ryoql::expanding::factory::new(
        ryo_ryoql::rooting::factory::new(operators(kit.clone()), kit.clone()),
        ryo_ryoql::checking::factory::new(kit.clone()),
        kit,
    )
}
pub(crate) fn checker<I: Instruments>(kit: I) -> impl CheckServicePort {
    ryo_ryoql::check::factory::new(
        ryo_ryoql::ryo_ql_syntax::factory::new(grammar(kit.clone()), kit.clone()),
        relations(kit.clone()),
        operators(kit.clone()),
        ryo_ryoql::conditions::factory::new(kit.clone()),
        ryo_ryoql::observation_inputs::factory::new(kit.clone()),
        ryo_ryoql::validation::factory::new(
            relations(kit.clone()),
            operators(kit.clone()),
            kit.clone(),
        ),
        ryo_ryoql::binding::factory::new(kit.clone()),
        ryo_ryoql::checking::factory::new(kit.clone()),
        expansion(kit.clone()),
        ryo_ryoql::linking::factory::new(kit.clone()),
        ryo_ryoql::operation_shapes::factory::new(operators(kit.clone()), kit.clone()),
        ryo_ryoql::remapping::factory::new(kit.clone()),
        ryo_ryoql::rooting::factory::new(operators(kit.clone()), kit.clone()),
        kit,
    )
}

pub(crate) fn reader() -> impl RyoQlSyntaxServicePort {
    ryo_ryoql::ryo_ql_syntax::factory::new(grammar(Off), Off)
}
