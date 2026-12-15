//! Construct the component behind its contract.
use super::interface::RelationsServicePort;
use super::service::RelationsService;
use instrumentation::Instruments;
use ryo_relations::catalog::interface::Catalog;

/// Bind the caller’s recorder and selected collaborators.
pub(crate) fn new(
    catalog: impl Catalog + Send + Sync,
    instruments: impl Instruments,
) -> impl RelationsServicePort {
    RelationsService::new(catalog, instruments)
}
