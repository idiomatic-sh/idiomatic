//! Source-word screening guarantee declared by a language.
use crate::connection::concepts::vocabulary::types::DeclaredColumn;

/// Source-word screening guarantee declared by a language.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SourceWords {
    /// Language declares screened source-word columns.
    Declared {
        /// Columns whose cells carry source words.
        columns: &'static [DeclaredColumn],
    },
    /// Language declares no source-word screening metadata.
    Undeclared,
}
