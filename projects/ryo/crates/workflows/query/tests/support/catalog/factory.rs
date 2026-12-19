//! Kernel catalog, symbol, table, tree, and operator factories shared by `ryo_query` tests and replays.
use instrumentation::Instruments;
use ryo_language::author::concepts::symbol_table::interface::SymbolTableServicePort;
use ryo_operators as ops;
use ryo_operators::compare::concepts::evaluation_binding::interface::EvaluationBindingServicePort;
use ryo_operators::compare::interface::CompareServicePort;
use ryo_operators::operator_catalog::concepts::operator_bindings;
use ryo_operators::operator_catalog::interface::OperatorCatalogServicePort;
use ryo_operators::scalar_bindings::interface::ScalarBindingsServicePort;
use ryo_operators::scalar_selection::interface::ScalarSelectionServicePort;
use ryo_relations::catalog::interface::CatalogServicePort;
use ryo_relations::description::interface::DescriptionServicePort;
use ryo_relations::terms::interface::TermsServicePort;
use ryo_symbols::intern::interface::InternServicePort;
use ryo_table::row_lookup::types::IndexSpare;
use ryo_table::table::interface::TableServicePort;
use ryo_tree::trees::interface::TreesServicePort;

/// Assembles a dictionary interning service bound to `kit`.
pub(crate) fn dictionaries<I>(kit: I) -> impl InternServicePort<Instruments = I>
where
    I: Instruments,
{
    let history = ryo_symbols::history::factory::new(kit.clone());
    let lookup = ryo_symbols::lookup::factory::new(kit.clone(), history);
    ryo_symbols::factory::new(kit, lookup)
}

/// Assembles the relation vocabulary terms service bound to `kit`.
pub(crate) fn terms<I>(kit: I) -> impl TermsServicePort + Send + Sync + Clone
where
    I: Instruments,
{
    ryo_relations::terms::factory::new(
        kit.clone(),
        ryo_relations::terms::collections::vocabularies::declaration_kind::factory::new(
            kit.clone(),
        ),
        ryo_relations::terms::collections::vocabularies::parameter_kind::factory::new(kit.clone()),
        ryo_relations::terms::collections::vocabularies::value_kind::factory::new(kit.clone()),
        ryo_relations::terms::collections::vocabularies::mapping_kind::factory::new(kit.clone()),
        ryo_relations::terms::collections::vocabularies::dependency_kind::factory::new(kit.clone()),
        ryo_relations::terms::collections::vocabularies::dependency_origin::factory::new(kit),
    )
}

/// Assembles the relation description service bound to `kit`.
pub(crate) fn description<I>(kit: I) -> impl DescriptionServicePort + Send + Sync + Clone
where
    I: Instruments,
{
    ryo_relations::description::factory::new(kit)
}

/// Assembles the relation catalog service bound to `kit`.
pub(crate) fn catalog<I>(kit: I) -> impl CatalogServicePort + Send + Sync
where
    I: Instruments,
{
    let desc = description(kit.clone());
    let vocab = terms(kit.clone());
    let cells = ryo_relations::cells::factory::new(kit.clone());
    let writer = ryo_relations::row_writer::factory::new(kit.clone());
    let form = ryo_relations::form::factory::new(cells.clone(), writer.clone(), kit.clone());
    ryo_relations::factory::new(desc, vocab, cells, writer, form, kit)
}

/// Assembles the language symbol table service bound to `kit`.
pub(crate) fn symbol_table<I>(kit: I) -> impl SymbolTableServicePort + Send + Sync + Clone
where
    I: Instruments,
{
    ryo_language::author::concepts::symbol_table::factory::new(terms(kit.clone()), kit)
}

/// Assembles the row table service bound to `kit`.
pub(crate) fn table<I>(kit: I) -> impl TableServicePort
where
    I: Instruments,
{
    let keys = ryo_table::row_key::factory::new(kit.clone());
    let lookup = ryo_table::row_lookup::factory::new(kit.clone(), IndexSpare::default());
    ryo_table::factory::new(kit, keys, lookup)
}

/// Assembles the syntax tree service bound to `kit`.
pub(crate) fn trees<I>(kit: I) -> impl TreesServicePort
where
    I: Instruments,
{
    let indexes = table(kit.clone()).row_lookup();
    let lookup = ryo_tree::tree_lookup::factory::new(
        kit.clone(),
        indexes,
        ryo_tree::numbering::factory::new(kit.clone()),
        ryo_tree::tree_text::factory::new(kit.clone()),
    );
    let cursor = kit.clone();
    ryo_tree::factory::new(
        kit.clone(),
        lookup.clone(),
        move || {
            ryo_tree::tree_read::factory::new(
                kit.clone(),
                ryo_tree::numbering::factory::new(kit.clone()),
                lookup.clone(),
                ryo_tree::tree_write::factory::new(kit.clone()),
            )
        },
        move || ryo_tree::locate::factory::new(cursor.clone()),
    )
}

/// Assembles the operator catalog service bound to `kit`.
pub(crate) fn operators<I>(kit: I) -> impl OperatorCatalogServicePort + Send + Sync
where
    I: Instruments,
{
    ops::operator_catalog::factory::new(operator_bindings::factory::new(kit.clone()), kit)
}

/// Assembles the scalar comparison and glob matching service bound to `kit`.
pub(crate) fn compare<I>(
    kit: I,
) -> impl CompareServicePort
+ Send
+ Sync
+ Clone
+ EvaluationBindingServicePort
+ ScalarBindingsServicePort<Selection: ScalarSelectionServicePort + Clone + Send + Sync>
where
    I: Instruments,
{
    let items = ops::scalar_selection::factory::new(kit.clone());
    let patterns = ops::compare::concepts::glob_pattern::factory::new(kit.clone());
    let globs = ops::compare::concepts::glob_matching::factory::new(kit.clone(), patterns);
    let scalar = ops::compare::concepts::scalar_evaluation::factory::new(kit.clone(), items);
    ops::compare::factory::new(
        ops::compare::concepts::evaluation_binding::factory::new(scalar, globs, kit.clone()),
        kit,
    )
}
