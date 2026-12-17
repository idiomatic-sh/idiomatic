//! Supply the full closed vocabulary at the test boundary.
use instrumentation::Instruments;
use ryo_relations::catalog::interface::CatalogServicePort;
use ryo_relations::terms::collections::vocabularies;
use ryo_relations::terms::interface::TermsServicePort;
/// Bind the test recorder to each vocabulary.
pub(crate) fn new(instruments: impl Instruments) -> impl TermsServicePort + Clone + Send + Sync {
    ryo_relations::terms::factory::new(
        instruments.clone(),
        vocabularies::declaration_kind::factory::new(instruments.clone()),
        vocabularies::parameter_kind::factory::new(instruments.clone()),
        vocabularies::value_kind::factory::new(instruments.clone()),
        vocabularies::mapping_kind::factory::new(instruments.clone()),
        vocabularies::dependency_kind::factory::new(instruments.clone()),
        vocabularies::dependency_origin::factory::new(instruments),
    )
}

/// Select the catalog and all row encoders on the same fixture recorder.
pub(crate) fn catalog(kit: impl Instruments) -> impl CatalogServicePort + Send + Sync {
    let cells = ryo_relations::cells::factory::new(kit.clone());
    let writer = ryo_relations::row_writer::factory::new(kit.clone());
    let form = ryo_relations::form::factory::new(cells.clone(), writer.clone(), kit.clone());
    ryo_relations::factory::new(
        ryo_relations::description::factory::new(kit.clone()),
        new(kit.clone()),
        cells,
        writer,
        form,
        kit,
    )
}
