//! Factory constructing the zero-copy `ts_yaml` outbound adapter.

use super::adapter::SyntaxTreeTsYamlAdapter;
use super::schemas;
use crate::outbound::syntax_tree::interface::SyntaxTreeOutboundPort;
use ryo_language::Instruments;
use std::sync::Arc;

/// Construct a reusable zero-copy `tree-sitter-yaml` `SyntaxTreeOutboundPort`.
pub(crate) fn new<I>(instruments: I) -> impl SyntaxTreeOutboundPort + Clone
where
    I: Instruments,
{
    let tables = Arc::new(schemas::build_tables(&schemas::yaml_language()));
    SyntaxTreeTsYamlAdapter::new(instruments, tables)
}
