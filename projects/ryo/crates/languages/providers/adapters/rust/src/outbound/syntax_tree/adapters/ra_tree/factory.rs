//! Factory constructing the zero-copy `ra_tree` syntax-tree adapter.

use super::adapter::{
    SyntaxTreeRaTreeAdapter, SyntaxTreeRaTreeReader, SyntaxTreeRaTreeService,
    SyntaxTreeViewServicePort,
};
use crate::domain::connection::interface::ConnectionServicePort;
use crate::domain::fields::interface::FieldsServicePort;
use crate::outbound::syntax_tree::interface::SyntaxTreeOutboundPort;
use ryo_language::Instruments;
use ryo_language::walk::concepts::tree_consumer::interface::TreeConsumerServicePort;

/// Construct a zero-shadow-tree `ra_ap_syntax` fact adapter.
pub(crate) fn new<I, F, K>(
    instruments: I,
    fields: F,
    connection: K,
) -> impl SyntaxTreeOutboundPort + Clone
where
    I: Instruments,
    F: FieldsServicePort + Clone + Send + Sync + 'static,
    K: ConnectionServicePort + Clone + Send + Sync + 'static,
{
    SyntaxTreeRaTreeAdapter::new(instruments, fields, connection)
}

impl<'a, I, F, K, C> SyntaxTreeViewServicePort<'a, I, F, C::Scopes>
    for SyntaxTreeRaTreeReader<'a, I, F, K, C>
where
    I: Instruments,
    F: FieldsServicePort,
    K: ConnectionServicePort,
    C: TreeConsumerServicePort,
{
    type View<'ast>
        = SyntaxTreeRaTreeService<'ast, I, F, C::Scopes>
    where
        'a: 'ast,
        I: 'ast,
        F: 'ast,
        C::Scopes: 'ast;
}
