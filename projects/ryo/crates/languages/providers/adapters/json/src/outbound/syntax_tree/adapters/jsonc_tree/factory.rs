//! Factory constructing the zero-copy `jsonc_tree` outbound adapter.

use super::adapter::SyntaxTreeJsoncTreeAdapter;
use crate::outbound::syntax_tree::interface::SyntaxTreeOutboundPort;
use ryo_language::Instruments;

/// Construct a reusable zero-copy `jsonc_parser` `SyntaxTreeOutboundPort`.
pub(crate) fn new<I>(instruments: I) -> impl SyntaxTreeOutboundPort + Clone
where
    I: Instruments,
{
    SyntaxTreeJsoncTreeAdapter::new(instruments)
}
