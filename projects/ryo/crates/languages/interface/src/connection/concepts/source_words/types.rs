//! Source-word screening guarantee declared by a language.
use super::interface::IdentifierClassifier;
use crate::connection::concepts::vocabulary::types::DeclaredColumn;

/// Source-word screening guarantee declared by a language.
#[derive(Clone, Copy)]
pub enum SourceWords {
    /// Language declares an identifier classifier and screened columns.
    Declared {
        /// Classifier distinguishing identifiers from other words.
        identifier: IdentifierClassifier,
        /// Columns whose cells carry source words.
        columns: &'static [DeclaredColumn],
    },
    /// Language declares no source-word screening metadata.
    Undeclared,
}
