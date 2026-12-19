//! Bind the catalog and word service once.
use super::interface::ClassificationServicePort;
use super::service::ClassificationService;
use instrumentation::Instruments;
use ryo_relations::catalog::interface::CatalogServicePort as Catalog;
use ryo_symbols::intern::interface::InternServicePort;

/// Install the chosen catalog, symbol service and measuring adapter.
pub fn new(
    catalog: impl Catalog + Send + Sync,
    dictionaries: impl InternServicePort,
    instruments: impl Instruments,
) -> impl ClassificationServicePort {
    ClassificationService::new(catalog, dictionaries, instruments)
}
