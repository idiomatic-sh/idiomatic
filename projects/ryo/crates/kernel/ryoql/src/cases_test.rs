//! Compose the real grammar and checker over the selected instrument.
use crate::check::interface::CheckServicePort;
use crate::check::types::QueryRequest;
use crate::check::types::{CallBinding, CheckCatalogs, InputChecks, ModuleChecks};
use crate::expanding::interface::ExpandingServicePort;
use crate::linking::interface::LinkingServicePort;
use crate::program_text::interface::ProgramTextServicePort;
use crate::query_tokens::types::QueryView;
use crate::ryo_ql_syntax::interface::RyoQlSyntaxServicePort;
use crate::ryo_ql_syntax::schema::{QueryModuleCatalog, QueryModuleSource};
use crate::ryo_ql_syntax::types::QueryModuleText;
use instrumentation::{Instruments, Off};
use ryo_operators::operator_catalog::interface::OperatorCatalogServicePort;
use ryo_relations::catalog::interface::CatalogServicePort;
pub(crate) const ROOT: &str =
    "let hits = select * from \"function\"; emit hits subject file key(file);";
pub(crate) const IMPORT: &str =
    "import pick from \"fragment\"; let hits=pick(); emit hits subject file key(file);";
pub(crate) const PARAMETERIZED_FILTER: &str = "param wanted: string; output relation<file:file>; let hits=select file from \"function\" where kind=$wanted; return hits;";
pub(crate) const FRAGMENT: &str = "output relation<file:file>; let hits=select file from \"function\" where kind=\"node\"; return hits;";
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
pub(crate) fn operators<I>(kit: I) -> impl OperatorCatalogServicePort + Send + Sync
where
    I: Instruments,
{
    ryo_operators::operator_catalog::factory::new(
        ryo_operators::operator_catalog::concepts::operator_bindings::factory::new(kit.clone()),
        kit,
    )
}
pub(crate) fn expansion<I>(kit: I) -> impl ExpandingServicePort
where
    I: Instruments,
{
    crate::expanding::factory::new(kit)
}
pub(crate) fn checker<I>(kit: I) -> impl CheckServicePort
where
    I: Instruments,
{
    checker_with_linker(kit.clone(), crate::linking::factory::new(kit))
}
pub(crate) fn checker_with_linker<I>(
    kit: I,
    linker: impl LinkingServicePort,
) -> impl CheckServicePort
where
    I: Instruments,
{
    crate::check::factory::new(
        crate::ryo_ql_syntax::factory::new(grammar(kit.clone()), kit.clone()),
        CheckCatalogs {
            catalog: relations(kit.clone()),
            operators: operators(kit.clone()),
            operation_shapes: crate::operation_shapes::factory::new(
                operators(kit.clone()),
                kit.clone(),
            ),
        },
        InputChecks {
            conditions: crate::kind_conditions::factory::new(kit.clone()),
            inputs: crate::observation_inputs::factory::new(kit.clone()),
            validation: crate::validation::factory::new(
                relations(kit.clone()),
                operators(kit.clone()),
                kit.clone(),
            ),
        },
        ModuleChecks {
            checking: crate::checking::factory::new(kit.clone()),
            expanding: expansion(kit.clone()),
            linking: linker,
            rooting: crate::rooting::factory::new(operators(kit.clone()), kit.clone()),
        },
        CallBinding {
            binding: crate::fragment_binding::factory::new(kit.clone()),
            remapping: crate::remapping::factory::new(kit.clone()),
        },
        kit,
    )
}
pub(crate) fn grammar<I>(kit: I) -> impl ProgramTextServicePort
where
    I: Instruments,
{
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
                QueryModuleSource::try_from(QueryModuleText {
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
        text: crate::cases::query(root, catalog),
        observations: vec![],
        hosted: vec![],
        named: vec![],
    }
}
pub(crate) fn parser() -> impl RyoQlSyntaxServicePort {
    crate::ryo_ql_syntax::factory::new(grammar(Off), Off)
}
#[test]
fn succeeds() {
    assert_eq!(
        crate::cases::query("hits", &catalog(&[])).to_string(),
        "hits"
    );
    let query = request(ROOT, &catalog(&[]));
    assert_eq!(usize::from(crate::cases::span(5, 9).start), 5);
    assert_eq!(<&str>::from(QueryView::from(&query.text)), ROOT);
}
