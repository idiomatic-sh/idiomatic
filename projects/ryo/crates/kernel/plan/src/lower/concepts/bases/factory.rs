//! Bases operations for the selected lowering graph.
use super::interface::BasesServicePort;
use super::service::BasesService;
use instrumentation::Instruments;
use ryo_relations::catalog::interface::CatalogServicePort;

/// Bind the recorder and selected collaborators.
pub fn new(
    catalog: impl CatalogServicePort,
    instruments: impl Instruments,
) -> impl BasesServicePort {
    BasesService::new(catalog, instruments)
}
