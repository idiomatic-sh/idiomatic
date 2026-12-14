//! Construct a layout reader for a Python worker.

/// Bind the node and link projections chosen by the provider.
pub(crate) fn new(
    nodes: impl crate::domain::node::interface::NodeServicePort,
    links: impl crate::domain::token_links::interface::TokenLinksServicePort,
    instruments: impl ryo_language::Instruments,
) -> impl super::interface::LayoutFactsServicePort {
    super::service::LayoutFactsService::new(nodes, links, instruments)
}
