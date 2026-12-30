//! Factory constructing the pure-Rust flat-preorder Elixir syntax-tree adapter.

use super::adapter::{ExTreeReader, ExTreeSession, ExTreeSessionService, SyntaxTreeTsTreeAdapter};
use crate::outbound::syntax_tree::interface::SyntaxTreeOutboundPort;
use ryo_language::walk::concepts::lexical_scope::interface::LexicalScopeServicePort;
use ryo_language::{ByteSpan, Instruments};

/// Construct a pure-Rust zero-shadow-tree Elixir fact adapter.
pub(crate) fn new<I, F, S>(instruments: I, make_scope: F) -> impl SyntaxTreeOutboundPort + Clone
where
    I: Instruments,
    F: Fn(I, ByteSpan) -> S + Clone + Send + Sync + 'static,
    S: LexicalScopeServicePort + 'static,
{
    SyntaxTreeTsTreeAdapter::new(instruments, make_scope)
}

impl<I, F, S, C> ExTreeSession<I, F, S> for ExTreeSessionService<'_, I, F, S, C>
where
    I: Instruments,
    F: Fn(I, ByteSpan) -> S + Clone + Send + Sync + 'static,
    S: LexicalScopeServicePort + 'static,
{
    type Tree<'ast, 'a>
        = ExTreeReader<'ast, 'a, I, F, S>
    where
        'ast: 'a,
        I: 'a,
        F: 'a,
        S: 'a;
}
