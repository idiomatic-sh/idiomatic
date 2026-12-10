//! What the `syntax` port asks of the outside: Rust source text in, the element table of its syntax tree out.

use super::types::{Output, SyntaxSource};
use ryo_language::{SourceWords, WalkError};

/// What every `syntax` adapter implements.
pub(crate) trait SyntaxPort: Send + Sync {
    /// Returns the source-word screening metadata owned by this parser adapter.
    fn source_words(&self) -> SourceWords;

    /// Walks Rust text into `out`, step by step, in preorder; macro arguments are read again under their call.
    ///
    /// # Errors
    ///
    /// Returns `WalkError::Library` if the syntax adapter refuses the file.
    fn read(&self, text: SyntaxSource<'_>, out: &mut impl Output) -> Result<(), WalkError>;
}
