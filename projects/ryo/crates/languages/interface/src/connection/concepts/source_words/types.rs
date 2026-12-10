//! Source-word screening guarantee declared by a language.

use super::interface::IdentifierTest;
use crate::connection::concepts::vocabulary::types::DeclaredColumn;
use core::fmt;

/// Source-word screening guarantee declared by a language.
#[derive(Clone, Copy)]
pub enum SourceWords {
    /// Language declares an identifier classifier and screened columns.
    Declared {
        /// Classifier distinguishing identifiers from other words.
        // ignore: idiomatic.arch/no-dyn-trait - heterogeneous language-plugin boundary (boxed/erased provider objects)
        identifier: &'static dyn IdentifierTest,
        /// Columns whose cells carry source words.
        columns: &'static [DeclaredColumn],
    },
    /// Language declares no source-word screening metadata.
    Undeclared,
}

impl fmt::Debug for SourceWords {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Declared { columns, .. } => f
                .debug_struct(stringify!(Declared))
                .field(stringify!(columns), columns)
                .finish_non_exhaustive(),
            Self::Undeclared => f.write_str(stringify!(Undeclared)),
        }
    }
}
