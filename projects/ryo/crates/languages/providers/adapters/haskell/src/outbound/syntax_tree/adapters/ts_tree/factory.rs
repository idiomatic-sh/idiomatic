//! Factory constructing the zero-copy flat-preorder Haskell syntax-tree adapter.

use super::adapter::{
    SyntaxTreeTsTreeAdapter, SyntaxTreeViewServicePort, TsTreeService, TsTreeSessionService,
};
use crate::domain::node::interface::NodeServicePort;
use crate::outbound::syntax_tree::interface::SyntaxTreeOutboundPort;
use crate::settings::Settings;
use ryo_language::Instruments;
use ryo_language::walk::concepts::tree_consumer::interface::TreeConsumerServicePort;

/// Construct a zero-shadow-tree flat-preorder Haskell fact adapter.
pub(crate) fn new<I, G>(
    settings: Settings,
    instruments: I,
    nodes: G,
) -> impl SyntaxTreeOutboundPort + Clone
where
    I: Instruments,
    G: NodeServicePort + Clone + Send + Sync + 'static,
{
    SyntaxTreeTsTreeAdapter::new(settings, instruments, nodes)
}

impl<'a, I, G, C> SyntaxTreeViewServicePort<'a, I, G, C::Scopes>
    for TsTreeSessionService<'a, I, G, C>
where
    I: Instruments,
    G: NodeServicePort,
    C: TreeConsumerServicePort,
{
    type View<'v>
        = TsTreeService<'v, I, G, C::Scopes>
    where
        'a: 'v,
        I: 'v,
        G: 'v,
        C::Scopes: 'v;
}
