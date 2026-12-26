//! Factory constructing the zero-copy `ruff_tree` syntax-tree adapter.

use super::adapter::SyntaxTreeRuffTreeAdapter;
use crate::domain::node::interface::NodeServicePort;
use crate::outbound::syntax_tree::interface::SyntaxTreeOutboundPort;
use crate::settings::Settings;
use ryo_language::Instruments;

/// Construct a zero-shadow-tree `ruff_python_parser` fact adapter.
pub(crate) fn new<I, G>(
    settings: Settings,
    instruments: I,
    nodes: G,
) -> impl SyntaxTreeOutboundPort + Clone
where
    I: Instruments,
    G: NodeServicePort + Clone + Send + Sync + 'static,
{
    SyntaxTreeRuffTreeAdapter::new(settings, instruments, nodes)
}
