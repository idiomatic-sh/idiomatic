//! Factory constructing the `pulldown_tree` outbound adapter.

use super::adapter::SyntaxTreePulldownTreeAdapter;
use crate::outbound::syntax_tree::interface::SyntaxTreeOutboundPort;
use ryo_language::Instruments;

/// Construct a reusable `pulldown-cmark` `SyntaxTreeOutboundPort`.
pub(crate) fn new<I>(instruments: I) -> impl SyntaxTreeOutboundPort + Clone
where
    I: Instruments,
{
    SyntaxTreePulldownTreeAdapter::new(instruments)
}
