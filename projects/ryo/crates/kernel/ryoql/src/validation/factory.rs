//! Bind caller-selected dependencies behind the component contract.
use super::interface::ValidationServicePort;
use super::service::ValidationService;
use instrumentation::Instruments;
use ryo_operators::operator_catalog::interface::OperatorCatalogServicePort;
use ryo_relations::catalog::interface::CatalogServicePort;
/// Bind the selected collaborators for all requests.
#[must_use = "use this service to process queries"]
pub fn new(
    catalog: impl CatalogServicePort + Send + Sync,
    operators: impl OperatorCatalogServicePort + Send + Sync,
    instruments: impl Instruments,
) -> impl ValidationServicePort {
    ValidationService::new(catalog, operators, instruments)
}
