//! Construct the flat-arena `html5gum` syntax-tree adapter.

use super::adapter::SyntaxTreeHtml5GumTreeAdapter;
use crate::outbound::syntax_tree::interface::SyntaxTreeOutboundPort;
use ryo_language::Instruments;

/// Construct a reusable `SyntaxTreeOutboundPort` backed by `html5gum`.
pub(crate) const fn new<I>(instruments: I) -> impl SyntaxTreeOutboundPort + Clone
where
    I: Instruments,
{
    SyntaxTreeHtml5GumTreeAdapter::new(instruments)
}
