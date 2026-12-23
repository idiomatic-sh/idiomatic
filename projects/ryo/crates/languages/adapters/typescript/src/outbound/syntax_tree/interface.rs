//! Source admission for a live tree.
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_tree_provider::interface::SyntaxTreeProviderServicePort;
/// Unchecked file bytes.
pub(crate) type Source<'a> = &'a [u8];
/// Parser input, retaining byte coordinates.
pub(crate) type Text<'a> = &'a str;
/// Check encoding before entering the parser.
pub(crate) trait SyntaxTreeOutboundPort: Send + Sync + 'static {
    /// Worker bound to this parser and its selected vocabulary.
    type Provider<'a>: SyntaxTreeProviderServicePort + From<&'a Self>
    where
        Self: 'a;
    /// Reject malformed UTF-8 without changing offsets.
    fn text<'a>(&self, source: Source<'a>) -> Result<Text<'a>, WalkError>;
}
