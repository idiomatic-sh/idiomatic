//! Construct the component behind its contract.
use super::{interface::RepeatsServicePort, service::RepeatsService};
use core::ops::Deref;
use instrumentation::Instruments;
use ryo_relations::catalog::interface::CatalogServicePort as Catalog;

/// Bind the selected collaborators for cross-file evaluation.
pub fn new<Cat, I>(catalog: Cat, instruments: I) -> impl RepeatsServicePort
where
    Cat: Deref<Target: Catalog> + Send + Sync,
    I: Instruments,
{
    RepeatsService::new(catalog, instruments)
}
