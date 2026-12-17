//! Compose the real grammar and checker over the selected instrument.
use crate::check::interface::CheckServicePort;
use crate::check::types::QueryRequest;
use crate::expanding::interface::ExpandingServicePort;
use crate::program_text::interface::ProgramTextServicePort;
use crate::query_tokens::types::QuerySpan;
use crate::ryo_ql_syntax::interface::RyoQlSyntaxServicePort;
use crate::ryo_ql_syntax::schema::{
    QueryBundle, QueryModuleCatalog, QueryModuleSource, RyoQlQuery,
};
use crate::ryo_ql_syntax::types::ModuleText;
use instrumentation::{Instruments, Off};
use ryo_operators::operator_catalog::interface::OperatorCatalogServicePort;
use ryo_relations::catalog::interface::CatalogServicePort;
pub(crate) const ROOT: &str =
    "let hits = select * from \"function\"; emit hits subject file key(file);";
pub(crate) const IMPORT: &str =
    "import pick from \"fragment\"; let hits=pick(); emit hits subject file key(file);";
pub(crate) const PARAMETERIZED_FILTER: &str = "param wanted: string; output relation<file:file>; let hits=select file from \"function\" where kind=$wanted; return hits;";
pub(crate) const FRAGMENT: &str = "output relation<file:file>; let hits=select file from \"function\" where kind=\"node\"; return hits;";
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
    crate::expanding::factory::new(
        crate::rooting::factory::new(operators(kit.clone()), kit.clone()),
        crate::checking::factory::new(kit.clone()),
        kit,
    )
}
pub(crate) fn checker<I: Instruments>(kit: I) -> impl CheckServicePort {
    crate::check::factory::new(
        crate::ryo_ql_syntax::factory::new(grammar(kit.clone()), kit.clone()),
        relations(kit.clone()),
        operators(kit.clone()),
        crate::conditions::factory::new(kit.clone()),
        crate::observation_inputs::factory::new(kit.clone()),
        crate::validation::factory::new(
            relations(kit.clone()),
            operators(kit.clone()),
            kit.clone(),
        ),
        crate::binding::factory::new(kit.clone()),
        crate::checking::factory::new(kit.clone()),
        expansion(kit.clone()),
        crate::linking::factory::new(kit.clone()),
        crate::operation_shapes::factory::new(operators(kit.clone()), kit.clone()),
        crate::remapping::factory::new(kit.clone()),
        crate::rooting::factory::new(operators(kit.clone()), kit.clone()),
        kit,
    )
}
pub(crate) fn grammar<I: Instruments>(kit: I) -> impl ProgramTextServicePort {
    crate::program_text::factory::new(
        crate::program_line::factory::new(
            crate::query_syntax::factory::new(
                crate::query_tokens::factory::new(kit.clone()),
                kit.clone(),
            ),
            crate::query_tokens::factory::new(kit.clone()),
            kit.clone(),
        ),
        crate::program::factory::new(kit.clone()),
        kit,
    )
}

pub(crate) fn catalog(modules: &[(&str, &str)]) -> QueryModuleCatalog {
    QueryModuleCatalog::try_from(
        modules
            .iter()
            .map(|&(id, text)| {
                QueryModuleSource::try_from(ModuleText {
                    id: id.into(),
                    text: text.into(),
                })
                .expect("named fixture module")
            })
            .collect::<Vec<_>>(),
    )
    .expect("distinct module names")
}
pub(crate) fn request(root: &str, catalog: &QueryModuleCatalog) -> QueryRequest {
    QueryRequest {
        text: RyoQlQuery::try_from(QueryBundle {
            id: "<query>".into(),
            text: root.into(),
            catalog,
        })
        .expect("named root"),
        observations: vec![],
        hosted: vec![],
        named: vec![],
    }
}
pub(crate) fn parser() -> impl RyoQlSyntaxServicePort {
    crate::ryo_ql_syntax::factory::new(grammar(Off), Off)
}
pub(crate) fn span(start: usize, end: usize) -> QuerySpan {
    QuerySpan {
        start: start.into(),
        end: end.into(),
    }
}

/// Compare the full half-open byte span produced by the front end with its independent oracle.
pub(crate) fn check_span(actual: QuerySpan, expected: QuerySpan, case: &str) {
    assert_eq!(actual, expected, "{case}");
}
