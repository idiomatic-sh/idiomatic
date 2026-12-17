//! Bases operations for the selected lowering graph.
use super::interface::ProjectionBasesServicePort;
use super::service::ProjectionBasesService;
use instrumentation::Instruments;
use ryo_relations::catalog::interface::CatalogServicePort;

/// Bind the recorder and selected collaborators.
pub fn new(
    catalog: impl CatalogServicePort,
    instruments: impl Instruments,
) -> impl ProjectionBasesServicePort {
    ProjectionBasesService::new(catalog, instruments)
}
