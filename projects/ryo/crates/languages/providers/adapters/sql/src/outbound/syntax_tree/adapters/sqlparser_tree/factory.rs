//! Bind the `sqlparser` syntax-tree adapter behind `SyntaxTreeOutboundPort`.

use super::adapter::{
    SqlSessionService, SqlTreeService, SyntaxTreeSqlparserTreeAdapter, TreeSession,
};
use crate::outbound::syntax_tree::interface::SyntaxTreeOutboundPort;
use ryo_language::Instruments;
use ryo_language::walk::concepts::tree_consumer::interface::TreeConsumerServicePort;

/// Construct the `sqlparser` syntax-tree adapter.
#[must_use = "constructs the sqlparser syntax-tree adapter"]
pub(crate) const fn new<I>(instruments: I) -> impl SyntaxTreeOutboundPort + Clone
where
    I: Instruments,
{
    SyntaxTreeSqlparserTreeAdapter::new(instruments)
}

impl<I, C> TreeSession<I, C::Scopes> for SqlSessionService<'_, I, C>
where
    I: Instruments,
    C: TreeConsumerServicePort,
{
    type Tree<'a>
        = SqlTreeService<'a, I, C::Scopes>
    where
        Self: 'a,
        I: 'a,
        C::Scopes: 'a;
}
