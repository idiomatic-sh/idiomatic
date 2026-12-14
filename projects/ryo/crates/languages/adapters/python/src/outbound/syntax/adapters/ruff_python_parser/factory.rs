//! Bind the selected inputs to the `ruff_python_parser` syntax adapter.

use crate::outbound::syntax::interface::SyntaxOutboundPort;

/// Build the parser behind the syntax port.
#[must_use = "returns a value that should be used by the caller"]
pub(crate) fn new<I>(
    settings: crate::settings::Settings,
    instruments: I,
    node_fields: impl crate::domain::node_fields::interface::NodeFields + Send + Sync,
    nodes: impl crate::domain::node::interface::NodeServicePort + Send + Sync,
) -> impl SyntaxOutboundPort<I>
where
    I: ryo_language::Instruments,
{
    super::adapter::SyntaxRuffPythonParserAdapter::new(settings, instruments, node_fields, nodes)
}
