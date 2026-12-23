//! Construct the live grammar provider.
use super::adapter::SyntaxTreeRaApSyntaxAdapter;
use super::adapter::{
    LiveTreeReader, NativeTreeSession, ParseSessionService, SyntaxTreeReader, TreeBinding,
};
use crate::domain::fields::interface::FieldsServicePort;
use crate::outbound::syntax_tree::interface::SyntaxTreeOutboundPort;
use ryo_language::Instruments;
use ryo_language::walk::concepts::syntax_tree_provider::interface::SyntaxTreeProviderServicePort;
/// Bind field classification and recording.
pub(crate) fn new<I>(
    kit: I,
    fields: impl FieldsServicePort<Instruments = I> + Send + Sync + 'static,
) -> impl SyntaxTreeOutboundPort
where
    I: Instruments,
{
    SyntaxTreeRaApSyntaxAdapter::new(kit, fields)
}

impl<P: SyntaxTreeProviderServicePort, C> NativeTreeSession for ParseSessionService<'_, P, C> {
    type Tree<'a, F: 'a, D: 'a> = SyntaxTreeReader<'a, F, D>;
}

impl<I, F> TreeBinding for SyntaxTreeRaApSyntaxAdapter<I, F> {
    type Reader<'a>
        = LiveTreeReader<'a, I, F>
    where
        Self: 'a;
}
impl<'a, I, F> From<&'a SyntaxTreeRaApSyntaxAdapter<I, F>> for LiveTreeReader<'a, I, F> {
    fn from(adapter: &'a SyntaxTreeRaApSyntaxAdapter<I, F>) -> Self {
        Self {
            kit: &adapter.kit,
            fields: &adapter.fields,
        }
    }
}
