//! Parser extensions for Rust source-word screening.
use ryo_language::NameText;
use ryo_language::connection::concepts::vocabulary::types::WordForm;

/// Rust parser capability for classifying candidate source words as identifiers.
pub(crate) trait SyntaxOutboundPort: Send + Sync + 'static {
    /// Classifies candidate texts as identifiers or non-identifiers for source-word screening.
    fn classify_source_words(&self, texts: &[NameText<'_>], out: &mut [WordForm]);
}
