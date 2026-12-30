//! Factory constructing the zero-copy `ra_tree` syntax-tree adapter.

use super::adapter::SyntaxTreeRaTreeAdapter;
use crate::domain::fields::interface::FieldsServicePort;
use crate::outbound::syntax_tree::interface::SyntaxTreeOutboundPort;
use ryo_language::connection::interface::ConnectionServicePort;
use ryo_language::walk::concepts::lexical_scope::interface::LexicalScopeServicePort;
use ryo_language::{ByteSpan, Instruments};

/// Construct a zero-shadow-tree `ra_ap_syntax` fact adapter.
pub(crate) fn new<I, F, K, B, S>(
    instruments: I,
    fields: F,
    connection: K,
    make_scope: B,
) -> impl SyntaxTreeOutboundPort + Clone
where
    I: Instruments,
    F: FieldsServicePort + Clone + Send + Sync + 'static,
    K: ConnectionServicePort + Clone + Send + Sync + 'static,
    B: Fn(I, ByteSpan) -> S + Clone + Send + Sync + 'static,
    S: LexicalScopeServicePort + 'static,
{
    SyntaxTreeRaTreeAdapter::new(instruments, fields, connection, make_scope)
}
