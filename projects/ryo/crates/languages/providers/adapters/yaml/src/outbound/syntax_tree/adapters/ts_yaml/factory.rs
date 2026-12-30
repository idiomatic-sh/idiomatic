//! Factory constructing the flat-preorder `ts_yaml` outbound adapter.

use super::adapter::{
    SyntaxTreeTsYamlAdapter, TsYamlSessionService, TsYamlTreeService, TsYamlViewSelection,
};
use crate::outbound::syntax_tree::interface::SyntaxTreeOutboundPort;
use ryo_language::Instruments;

/// Construct a reusable flat-preorder YAML 1.2 `SyntaxTreeOutboundPort`.
pub(crate) fn new<I>(instruments: I) -> impl SyntaxTreeOutboundPort + Clone
where
    I: Instruments,
{
    SyntaxTreeTsYamlAdapter::new(instruments)
}

impl<I, C> TsYamlViewSelection<I> for TsYamlSessionService<'_, I, C>
where
    I: Instruments,
{
    type View<'v>
        = TsYamlTreeService<'v, I>
    where
        I: 'v;
}
