//! Factory constructing the pure-Rust flat-preorder Bash syntax-tree adapter.

use super::adapter::{
    FlatTreeReader, FlatTreeSessionService, SyntaxTreeFlatTreeAdapter, SyntaxTreeViewServicePort,
};
use crate::domain::node::interface::NodeServicePort;
use crate::outbound::syntax_tree::interface::SyntaxTreeOutboundPort;
use crate::settings::Settings;
use ryo_language::Instruments;
use ryo_language::walk::concepts::tree_consumer::interface::TreeConsumerServicePort;

/// Construct a pure-Rust flat-preorder Bash fact adapter.
pub(crate) fn new<I, G>(
    settings: Settings,
    instruments: I,
    nodes: G,
) -> impl SyntaxTreeOutboundPort + Clone
where
    I: Instruments,
    G: NodeServicePort + Clone + Send + Sync + 'static,
{
    SyntaxTreeFlatTreeAdapter::new(settings, instruments, nodes)
}

impl<'a, I, G, C> SyntaxTreeViewServicePort<'a, I, C::Scopes> for FlatTreeSessionService<'a, I, G, C>
where
    I: Instruments,
    G: NodeServicePort + Send + Sync + 'static,
    C: TreeConsumerServicePort,
{
    type View<'ast>
        = FlatTreeReader<'ast, I, C::Scopes>
    where
        'a: 'ast,
        I: 'ast,
        C::Scopes: 'ast;
}
