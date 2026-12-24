//! Bind the zero-shadow-tree Oxc syntax-tree adapter behind its outbound port.

use super::adapter::{OxcTreeReader, OxcTreeSessionService, SyntaxTreeOxcTreeAdapter, TreeSession};
use crate::outbound::syntax_tree::interface::SyntaxTreeOutboundPort;
use ryo_language::Instruments;
use ryo_language::author::concepts::decoded::interface::DecodedServicePort;

/// Construct the zero-shadow-tree Oxc syntax-tree adapter behind its outbound port.
#[must_use = "constructs the zero-shadow-tree Oxc syntax-tree adapter"]
pub(crate) fn new<I, D>(instruments: I, decoder: D) -> impl SyntaxTreeOutboundPort
where
    I: Instruments,
    D: DecodedServicePort + Send + Sync + 'static,
{
    SyntaxTreeOxcTreeAdapter::new(instruments, decoder)
}

impl<I, D, C> TreeSession<I, D> for OxcTreeSessionService<'_, I, D, C>
where
    I: Instruments,
    D: DecodedServicePort,
{
    type Tree<'ast, 'a>
        = OxcTreeReader<'ast, 'a, I, D>
    where
        'ast: 'a,
        I: 'a,
        D: 'a;
}
