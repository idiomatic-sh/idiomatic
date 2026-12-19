//! Bind caller-selected dependencies behind the component contract.
use super::interface::OperationShapesServicePort;
use super::service::OperationShapesService;
use instrumentation::Instruments;
use ryo_operators::operator_catalog::interface::OperatorCatalogServicePort;
/// Bind the selected collaborators for all requests.
#[must_use = "use this service to process queries"]
pub fn new(
    operators: impl OperatorCatalogServicePort + Send + Sync,
    instruments: impl Instruments,
) -> impl OperationShapesServicePort {
    OperationShapesService::new(operators, instruments)
}
