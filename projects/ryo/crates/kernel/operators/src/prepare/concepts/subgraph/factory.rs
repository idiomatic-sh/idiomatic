//! Discover closed partition subgraphs in the bound plan.
use super::interface::SubgraphServicePort;
use super::service::SubgraphService;
use instrumentation::Instruments;

/// Discover closed partition subgraphs in the bound plan.
pub fn new<I>(instruments: I) -> impl SubgraphServicePort
where
    I: Instruments,
{
    SubgraphService::new(instruments)
}
