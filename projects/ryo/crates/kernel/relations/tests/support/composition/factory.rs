use instrumentation::Instruments;
use ryo_relations::catalog::interface::CatalogServicePort;
use ryo_relations::row_writer::interface::RowWriterServicePort;
use ryo_relations::terms::collections::vocabularies;

/// Build the measured production graph in the test, replay or example caller.
pub(crate) fn catalog(instruments: impl Instruments) -> impl CatalogServicePort + Send + Sync {
    let writer = ryo_relations::row_writer::factory::new(instruments.clone());
    with_writer(writer, instruments)
}

/// Exercise the same composition with a selected report destination.
pub(crate) fn with_writer(
    writer: impl RowWriterServicePort + Clone + Send + Sync,
    instruments: impl Instruments,
) -> impl CatalogServicePort + Send + Sync {
    let description = ryo_relations::description::factory::new(instruments.clone());
    let terms = ryo_relations::terms::factory::new(
        instruments.clone(),
        vocabularies::declaration_kind::factory::new(instruments.clone()),
        vocabularies::parameter_kind::factory::new(instruments.clone()),
        vocabularies::value_kind::factory::new(instruments.clone()),
        vocabularies::mapping_kind::factory::new(instruments.clone()),
        vocabularies::dependency_kind::factory::new(instruments.clone()),
        vocabularies::dependency_origin::factory::new(instruments.clone()),
    );
    let cells = ryo_relations::cells::factory::new(instruments.clone());
    let form =
        ryo_relations::form::factory::new(cells.clone(), writer.clone(), instruments.clone());
    ryo_relations::factory::new(description, terms, cells, writer, form, instruments)
}
