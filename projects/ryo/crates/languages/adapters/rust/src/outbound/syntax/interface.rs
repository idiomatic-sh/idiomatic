//! Parser extensions for Rust source-word screening.
use crate::domain::fields::interface::FieldsServicePort;
use crate::domain::syntax::types::LiteralDecoder;
use ryo_language::NameText;
use ryo_language::connection::concepts::vocabulary::types::WordForm;
use ryo_language::walk::concepts::syntax_session::interface::SyntaxSessionServicePort;
use ryo_language::walk::concepts::syntax_visit::interface::SyntaxVisitServicePort;

/// Rust parser capability for classifying candidate source words as identifiers.
pub(crate) trait SyntaxOutboundPort: Send + Sync + 'static {
    /// Native reader retaining the selected field classifier and sink.
    type Native<'a,F:FieldsServicePort+'a,V:SyntaxVisitServicePort+'a>: SyntaxSessionServicePort
        + From<(&'a Self,&'a F,&'a mut V)>;
    /// Decode string values only when requested by a relation.
    fn string_decoder(&self) -> LiteralDecoder;
    /// Classifies candidate texts as identifiers or non-identifiers for source-word screening.
    fn classify_source_words(&self, texts: &[NameText<'_>], out: &mut [WordForm]);
}
