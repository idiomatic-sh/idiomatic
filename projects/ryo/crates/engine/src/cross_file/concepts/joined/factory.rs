//! Construct the component behind its contract.
use super::{interface::JoinedServicePort, service::JoinedService};
use instrumentation::Instruments;
use ryo_relations::catalog::interface::Catalog;
use std::sync::Arc;
/// Bind the selected collaborators for cross-file evaluation.
pub(crate) fn new<Cat, I, D>(
    catalog: Arc<Cat>,
    dictionaries: D,
    instruments: I,
) -> impl JoinedServicePort
where
    D: ryo_symbols::intern::interface::InternServicePort,
    Cat: Catalog + Send + Sync,
    I: Instruments,
{
    JoinedService::new(catalog, dictionaries, instruments)
}
