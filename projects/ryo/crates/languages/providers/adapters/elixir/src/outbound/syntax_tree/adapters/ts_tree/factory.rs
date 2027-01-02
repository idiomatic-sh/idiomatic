//! Factory constructing the pure-Rust flat-preorder Elixir syntax-tree adapter.

use super::adapter::{ExTreeReader, ExTreeSession, ExTreeSessionService, SyntaxTreeTsTreeAdapter};
use crate::outbound::syntax_tree::interface::SyntaxTreeOutboundPort;
use ryo_language::Instruments;
use ryo_language::walk::concepts::tree_consumer::interface::TreeConsumerServicePort;

/// Construct a pure-Rust zero-shadow-tree Elixir fact adapter.
pub(crate) fn new<I>(instruments: I) -> impl SyntaxTreeOutboundPort + Clone
where
    I: Instruments,
{
    SyntaxTreeTsTreeAdapter::new(instruments)
}

impl<I, C> ExTreeSession<I, C::Scopes> for ExTreeSessionService<'_, I, C>
where
    I: Instruments,
    C: TreeConsumerServicePort,
{
    type Tree<'ast, 'a>
        = ExTreeReader<'ast, 'a, I, C::Scopes>
    where
        'ast: 'a,
        I: 'a,
        C::Scopes: 'a;
}
