//! Bind the zero-copy `tree-sitter-go` syntax-tree adapter behind `SyntaxTreeOutboundPort`.

use super::adapter::SyntaxTreeTsGoAdapter;
use super::schemas;
use crate::outbound::syntax_tree::interface::SyntaxTreeOutboundPort;
use ryo_language::walk::concepts::lexical_scope::interface::LexicalScopeServicePort;
use ryo_language::{ByteSpan, Instruments};
use std::sync::Arc;

/// Construct the zero-copy `tree-sitter-go` syntax-tree adapter.
#[must_use = "constructs the zero-copy tree-sitter-go syntax-tree adapter"]
pub(crate) fn new<I, F, S>(
    instruments: I,
    make_scope: F,
) -> impl SyntaxTreeOutboundPort + Clone
where
    I: Instruments,
    F: Fn(I, ByteSpan) -> S + Clone + Send + Sync + 'static,
    S: LexicalScopeServicePort + 'static,
{
    let tables = Arc::new(schemas::build_tables());
    SyntaxTreeTsGoAdapter::new(instruments, tables, make_scope)
}
