//! Bind the catalog and word service once.
use super::{interface::ClassificationServicePort, service::ClassificationService};
/// Install the chosen catalog, symbol service and measuring adapter.
pub(crate) fn new(
    catalog: impl ryo_relations::catalog::interface::Catalog + Send + Sync,
    dictionaries: impl ryo_symbols::intern::interface::InternServicePort,
    instruments: impl instrumentation::Instruments,
) -> impl ClassificationServicePort {
    ClassificationService::new(catalog, dictionaries, instruments)
}
