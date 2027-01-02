//! Factory constructing the flat-preorder `ts_yaml` outbound adapter.

use super::adapter::{
    SyntaxTreeTsYamlAdapter, TsYamlSessionService, TsYamlTreeService, TsYamlViewSelection,
};
use super::types::TsYamlStorage;
use crate::outbound::syntax_tree::interface::SyntaxTreeOutboundPort;
use ryo_language::Instruments;
use ryo_language::walk::concepts::tree_consumer::interface::TreeConsumerServicePort;

/// Construct a reusable flat-preorder YAML 1.2 `SyntaxTreeOutboundPort`.
pub(crate) fn new<I>(instruments: I) -> impl SyntaxTreeOutboundPort<Storage = TsYamlStorage> + Clone
where
    I: Instruments,
{
    SyntaxTreeTsYamlAdapter::new(instruments)
}

impl<I, C> TsYamlViewSelection<I> for TsYamlSessionService<'_, I, C>
where
    I: Instruments,
    C: TreeConsumerServicePort,
{
    type View<'v>
        = TsYamlTreeService<'v, I>
    where
        I: 'v;
}
