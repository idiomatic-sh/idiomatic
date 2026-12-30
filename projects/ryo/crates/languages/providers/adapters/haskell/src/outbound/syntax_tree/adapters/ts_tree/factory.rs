//! Factory constructing the zero-copy flat-preorder Haskell syntax-tree adapter.

use super::adapter::SyntaxTreeTsTreeAdapter;
use crate::domain::node::interface::NodeServicePort;
use crate::outbound::syntax_tree::interface::SyntaxTreeOutboundPort;
use crate::settings::Settings;
use ryo_language::walk::concepts::lexical_scope::interface::LexicalScopeServicePort;
use ryo_language::{ByteSpan, Instruments};

/// Construct a zero-shadow-tree flat-preorder Haskell fact adapter.
pub(crate) fn new<I, G, F, S>(
    settings: Settings,
    instruments: I,
    nodes: G,
    make_scope: F,
) -> impl SyntaxTreeOutboundPort + Clone
where
    I: Instruments,
    G: NodeServicePort + Clone + Send + Sync + 'static,
    F: Fn(I, ByteSpan) -> S + Clone + Send + Sync + 'static,
    S: LexicalScopeServicePort + 'static,
{
    SyntaxTreeTsTreeAdapter::new(settings, instruments, nodes, make_scope)
}
