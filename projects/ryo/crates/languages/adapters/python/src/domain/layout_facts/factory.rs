//! Construct a layout reader for a Python worker.
use super::interface::LayoutFactsServicePort;
use super::service::LayoutFactsService;
use crate::domain::node::interface::NodeServicePort;
use crate::domain::token_links::interface::TokenLinksServicePort;
use ryo_language::Instruments;

/// Bind the node and link projections chosen by the provider.
pub(crate) fn new(
    nodes: impl NodeServicePort,
    links: impl TokenLinksServicePort,
    instruments: impl Instruments,
) -> impl LayoutFactsServicePort {
    LayoutFactsService::new(nodes, links, instruments)
}
