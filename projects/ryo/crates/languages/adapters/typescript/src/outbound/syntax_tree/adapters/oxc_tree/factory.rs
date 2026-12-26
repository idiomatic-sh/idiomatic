//! Bind the zero-shadow-tree Oxc syntax-tree adapter behind its outbound port.

use super::adapter::SyntaxTreeOxcTreeAdapter;
use crate::outbound::syntax_tree::interface::SyntaxTreeOutboundPort;
use ryo_language::Instruments;
use ryo_language::author::concepts::decoded::interface::DecodedServicePort;

/// Construct the zero-shadow-tree Oxc syntax-tree adapter behind its outbound port.
#[must_use = "constructs the zero-shadow-tree Oxc syntax-tree adapter"]
pub(crate) fn new<I, D>(instruments: I, decoder: D) -> impl SyntaxTreeOutboundPort + Clone
where
    I: Instruments,
    D: DecodedServicePort + Clone + Send + Sync + 'static,
{
    SyntaxTreeOxcTreeAdapter::new(instruments, decoder)
}
