//! Factory constructing the canonical `toml_tree` outbound adapter.

use super::adapter::SyntaxTreeTomlTreeAdapter;
use crate::outbound::syntax_tree::interface::SyntaxTreeOutboundPort;
use ryo_language::Instruments;

/// Construct a reusable `toml_parser` `SyntaxTreeOutboundPort`.
pub(crate) fn new<I>(instruments: I) -> impl SyntaxTreeOutboundPort + Clone
where
    I: Instruments,
{
    SyntaxTreeTomlTreeAdapter::new(instruments)
}
