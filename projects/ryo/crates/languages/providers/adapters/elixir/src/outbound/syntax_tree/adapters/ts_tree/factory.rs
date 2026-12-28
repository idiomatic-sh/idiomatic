//! Factory constructing the pure-Rust flat-preorder Elixir syntax-tree adapter.

use super::adapter::{ExTreeReader, ExTreeSession, ExTreeSessionService, SyntaxTreeTsTreeAdapter};
use super::passes::bindings::ScopeBuilderServicePort;
use super::types::ExScopeFactory;
use crate::outbound::syntax_tree::interface::SyntaxTreeOutboundPort;
use core::marker::PhantomData;
use ryo_language::walk::concepts::lexical_scope::interface::LexicalScopeServicePort;
use ryo_language::{ByteSpan, Instruments};

/// Construct a pure-Rust zero-shadow-tree Elixir fact adapter.
pub(crate) fn new<I, F, S>(instruments: I, make_scope: F) -> impl SyntaxTreeOutboundPort + Clone
where
    I: Instruments,
    F: Fn(I, ByteSpan) -> S + Clone + Send + Sync + 'static,
    S: LexicalScopeServicePort + 'static,
{
    SyntaxTreeTsTreeAdapter::new(instruments, ExScopeFactory(make_scope, PhantomData))
}

impl<I, F, C> ExTreeSession<I, F> for ExTreeSessionService<'_, I, F, C>
where
    I: Instruments,
    F: ScopeBuilderServicePort<I>,
{
    type Tree<'ast, 'a>
        = ExTreeReader<'ast, 'a, I, F>
    where
        'ast: 'a,
        I: 'a,
        F: 'a;
}
