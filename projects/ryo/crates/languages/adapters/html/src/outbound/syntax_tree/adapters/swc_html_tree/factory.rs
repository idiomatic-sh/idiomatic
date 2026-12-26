//! Construct the zero-copy `swc_html_parser` syntax-tree adapter.

use super::adapter::SyntaxTreeSwcHtmlTreeAdapter;
use crate::outbound::syntax_tree::interface::SyntaxTreeOutboundPort;
use ryo_language::Instruments;

/// Construct a reusable `SyntaxTreeOutboundPort` backed by `swc_html_parser`.
pub(crate) const fn new<I>(instruments: I) -> impl SyntaxTreeOutboundPort + Clone
where
    I: Instruments,
{
    SyntaxTreeSwcHtmlTreeAdapter::new(instruments)
}
