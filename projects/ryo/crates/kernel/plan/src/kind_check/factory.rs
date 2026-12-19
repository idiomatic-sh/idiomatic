//! Bind the selected relation and comparison policies.
use super::interface::KindCheckServicePort;
use super::service::KindCheckService;
use instrumentation::Instruments;
use ryo_operators::compare::interface::CompareServicePort;
use ryo_relations::catalog::interface::CatalogServicePort;
/// Validate requested kinds against the active language vocabulary.
pub fn new(
    catalog: impl CatalogServicePort + Send + Sync,
    compare: impl CompareServicePort + Send + Sync,
    instruments: impl Instruments,
) -> impl KindCheckServicePort {
    KindCheckService::new(catalog, compare, instruments)
}
