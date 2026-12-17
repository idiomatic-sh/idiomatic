//! Construct the component behind its contract.
use super::interface::RelationsServicePort;
use super::service::RelationsService;
use instrumentation::Instruments;
use ryo_relations::catalog::interface::CatalogServicePort;

/// Bind the caller’s recorder and selected collaborators.
pub fn new(
    catalog: impl CatalogServicePort + Send + Sync,
    instruments: impl Instruments,
) -> impl RelationsServicePort {
    RelationsService::new(catalog, instruments)
}
