//! Parser extensions for Rust source-word screening.
use crate::domain::fields::interface::FieldsServicePort;
use crate::domain::syntax::types::Directive;
use crate::domain::syntax::types::LiteralDecoder;
use ryo_language::NameText;
use ryo_language::SyntaxProperty;
use ryo_language::author::types::ByteSlice;
use ryo_language::connection::concepts::vocabulary::types::WordForm;
use ryo_language::walk::concepts::syntax_session::interface::SyntaxSessionServicePort;
use ryo_language::walk::concepts::syntax_stream::schema::ScopedAnnotation;
use ryo_language::walk::concepts::syntax_stream::schema::SyntaxValue;
use ryo_language::walk::concepts::syntax_visit::interface::SyntaxVisitServicePort;

/// Rust parser capability for classifying candidate source words as identifiers.
pub(crate) trait SyntaxOutboundPort: Send + Sync + 'static {
    /// Native reader retaining the selected field classifier and sink.
    type Native<'a,F:FieldsServicePort+'a,V:SyntaxVisitServicePort+'a>: SyntaxSessionServicePort
        + From<(&'a Self,&'a F,&'a mut V)>;
    /// Read one scalar on a captured range.
    fn fact(
        &self,
        file: NameText<'_>,
        source: ByteSlice<'_>,
        property: SyntaxProperty,
    ) -> SyntaxValue;
    /// Read scoped level directives from parsed attributes.
    fn directives(
        &self,
        source: ByteSlice<'_>,
        annotations: &[ScopedAnnotation],
        facts: &mut Vec<Directive>,
    );
    /// Decode string values only when requested by a relation.
    fn string_decoder(&self) -> LiteralDecoder;
    /// Classifies candidate texts as identifiers or non-identifiers for source-word screening.
    fn classify_source_words(&self, texts: &[NameText<'_>], out: &mut [WordForm]);
}
