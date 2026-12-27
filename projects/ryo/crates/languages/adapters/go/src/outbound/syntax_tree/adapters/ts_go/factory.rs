//! Bind the zero-copy `tree-sitter-go` syntax-tree adapter behind `SyntaxTreeOutboundPort`.

use super::adapter::SyntaxTreeTsGoAdapter;
use super::schemas;
use crate::outbound::syntax_tree::interface::SyntaxTreeOutboundPort;
use ryo_language::Instruments;
use std::sync::Arc;

/// Construct the zero-copy `tree-sitter-go` syntax-tree adapter.
#[must_use = "constructs the zero-copy tree-sitter-go syntax-tree adapter"]
pub(crate) fn new<I>(instruments: I) -> impl SyntaxTreeOutboundPort + Clone
where
    I: Instruments,
{
    let tables = Arc::new(schemas::build_tables());
    SyntaxTreeTsGoAdapter::new(instruments, tables)
}
