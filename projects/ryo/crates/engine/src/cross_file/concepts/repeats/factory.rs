//! Construct the component behind its contract.
use super::{interface::RepeatsServicePort, service::RepeatsService};
use instrumentation::Instruments;
use ryo_relations::catalog::interface::Catalog;
use std::sync::Arc;
/// Bind the selected collaborators for cross-file evaluation.
pub(crate) fn new<Cat, I>(catalog: Arc<Cat>, instruments: I) -> impl RepeatsServicePort
where
    Cat: Catalog + Send + Sync,
    I: Instruments,
{
    RepeatsService::new(catalog, instruments)
}
