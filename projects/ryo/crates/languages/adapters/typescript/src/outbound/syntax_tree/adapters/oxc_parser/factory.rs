//! Construct the live grammar provider.
use super::adapter::SyntaxTreeOxcParserAdapter;
use super::adapter::{
    LiveTreeReader, NativeTreeSession, ParseSessionService, SyntaxTreeReader, TreeBinding,
};
use super::grammar_writer::{ExpressionTraversal, ExpressionWriter};
use super::pattern_writer::{PatternEventReader, PatternTraversal, RegexFacts};
use crate::domain::field_holding::interface::FieldHoldingServicePort;
use crate::outbound::syntax_tree::interface::SyntaxTreeOutboundPort;
use oxc_regular_expression::visit::RegExpAstKind;
use ryo_language::Instruments;
use ryo_language::author::concepts::decoded::interface::DecodedServicePort;
use ryo_language::walk::concepts::syntax_tree_provider::interface::SyntaxTreeProviderServicePort;
/// Bind field classification and recording.
pub(crate) fn new<I>(
    kit: I,
    fields: impl FieldHoldingServicePort<Instruments = I>,
    decoder: impl DecodedServicePort + Send + Sync + 'static,
) -> impl SyntaxTreeOutboundPort
where
    I: Instruments,
{
    SyntaxTreeOxcParserAdapter::new(kit, fields, decoder)
}

impl<P: SyntaxTreeProviderServicePort, C> NativeTreeSession for ParseSessionService<'_, P, C> {
    type Tree<'a, F: 'a, D: 'a> = SyntaxTreeReader<'a, F, D>;
}

impl<F, D> ExpressionTraversal for SyntaxTreeReader<'_, F, D> {
    type Writer<'a> = ExpressionWriter<'a>;
}
impl PatternTraversal for RegexFacts {
    type Reader<'a, 'ast: 'a> = PatternEventReader<'a, RegExpAstKind<'ast>>;
}

impl<I, F, D> TreeBinding for SyntaxTreeOxcParserAdapter<I, F, D> {
    type Reader<'a>
        = LiveTreeReader<'a, I, F, D>
    where
        Self: 'a;
}
impl<'a, I, F, D> From<&'a SyntaxTreeOxcParserAdapter<I, F, D>> for LiveTreeReader<'a, I, F, D> {
    fn from(adapter: &'a SyntaxTreeOxcParserAdapter<I, F, D>) -> Self {
        Self {
            kit: &adapter.kit,
            fields: &adapter.fields,
            decoder: &adapter.decoder,
        }
    }
}
