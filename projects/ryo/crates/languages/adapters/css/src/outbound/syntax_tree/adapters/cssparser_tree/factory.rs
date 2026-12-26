//! Bind the zero-copy `cssparser` syntax-tree adapter behind `SyntaxTreeOutboundPort`.

use super::adapter::SyntaxTreeCssparserTreeAdapter;
use crate::outbound::syntax_tree::interface::SyntaxTreeOutboundPort;
use ryo_language::Instruments;

/// Construct the zero-copy `cssparser` syntax-tree adapter.
#[must_use = "constructs the zero-copy cssparser syntax-tree adapter"]
pub(crate) const fn new<I>(instruments: I) -> impl SyntaxTreeOutboundPort + Clone
where
    I: Instruments,
{
    SyntaxTreeCssparserTreeAdapter::new(instruments)
}
