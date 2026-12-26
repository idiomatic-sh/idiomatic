//! Bind the `sqlparser` syntax-tree adapter behind `SyntaxTreeOutboundPort`.

use super::adapter::{
    SqlSessionService, SqlTreeService, SyntaxTreeSqlparserTreeAdapter, TreeSession,
};
use crate::outbound::syntax_tree::interface::SyntaxTreeOutboundPort;
use ryo_language::walk::concepts::lexical_scope::interface::LexicalScopeServicePort;
use ryo_language::{ByteSpan, Instruments};

/// Construct the `sqlparser` syntax-tree adapter.
#[must_use = "constructs the sqlparser syntax-tree adapter"]
pub(crate) const fn new<I, F, S>(
    instruments: I,
    make_scope: F,
) -> impl SyntaxTreeOutboundPort + Clone
where
    I: Instruments,
    F: Fn(I, ByteSpan) -> S + Clone + Send + Sync + 'static,
    S: LexicalScopeServicePort + 'static,
{
    SyntaxTreeSqlparserTreeAdapter::new(instruments, make_scope)
}

impl<I, F, S, C> TreeSession<I, F, S> for SqlSessionService<'_, I, F, S, C>
where
    I: Instruments,
    F: Fn(I, ByteSpan) -> S + Clone + Send + Sync + 'static,
    S: LexicalScopeServicePort + 'static,
{
    type Tree<'a>
        = SqlTreeService<'a, I, F, S>
    where
        Self: 'a,
        I: 'a,
        F: 'a,
        S: 'a;
}
