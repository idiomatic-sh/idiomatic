//! Construct the component behind its contract.
use super::interface::JoinedServicePort;
use super::service::JoinedService;
use instrumentation::Instruments;
use ryo_relations::catalog::interface::CatalogServicePort as Catalog;
use ryo_symbols::intern::interface::InternServicePort;
use std::sync::Arc;

/// Bind the selected collaborators for cross-file evaluation.
pub(crate) fn new<Cat, I, D>(
    catalog: Arc<Cat>,
    dictionaries: D,
    instruments: I,
) -> impl JoinedServicePort
where
    D: InternServicePort,
    Cat: Catalog + Send + Sync,
    I: Instruments,
{
    JoinedService::new(catalog, dictionaries, instruments)
}
