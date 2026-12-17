//! Construct the component behind its contract.
use super::interface::JoinedServicePort;
use super::service::JoinedService;
use instrumentation::Instruments;
use ryo_relations::catalog::interface::CatalogServicePort as Catalog;
use ryo_symbols::intern::interface::InternServicePort;
use std::ops::Deref;

/// Bind the selected collaborators for cross-file evaluation.
pub fn new<Cat, I, D, C>(catalog: C, dictionaries: D, instruments: I) -> impl JoinedServicePort
where
    D: InternServicePort,
    C: Deref<Target = Cat> + Send + Sync,
    Cat: Catalog,
    I: Instruments,
{
    JoinedService::new(catalog, dictionaries, instruments)
}
