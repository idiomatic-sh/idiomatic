//! Factory constructing the zero-copy `tree-sitter-elixir` syntax-tree adapter.

use super::adapter::{ExTreeReader, ExTreeSession, ExTreeSessionService, SyntaxTreeTsTreeAdapter};
use super::passes::bindings::ScopeBuilderServicePort;
use super::types::ExScopeBuilderService;
use crate::domain::node::interface::NodeServicePort;
use crate::outbound::syntax_tree::interface::SyntaxTreeOutboundPort;
use core::marker::PhantomData;
use ryo_language::walk::concepts::lexical_scope::interface::LexicalScopeServicePort;
use ryo_language::{ByteSpan, Instruments};

/// Construct a zero-shadow-tree `tree-sitter-elixir` fact adapter.
pub(crate) fn new<I, G, F, S>(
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
    SyntaxTreeTsTreeAdapter::new(
        instruments,
        nodes,
        ExScopeBuilderService(make_scope, PhantomData),
    )
}

impl<I, G, F, C> ExTreeSession<I, G, F> for ExTreeSessionService<'_, I, G, F, C>
where
    I: Instruments,
    G: NodeServicePort + Send + Sync + 'static,
    F: ScopeBuilderServicePort<I>,
{
    type Tree<'ast, 'a>
        = ExTreeReader<'ast, 'a, I, G, F>
    where
        'ast: 'a,
        I: 'a,
        G: 'a,
        F: 'a;
}
