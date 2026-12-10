//! What the `syntax` port asks of the outside: typescript text and the dialect it is read in, the numbered file tree out.

use super::types::{SyntaxSource, WalkBuffers, Wants};
use crate::domain::syntax::types::Dialect;
use ryo_language::{FileTreeWriter, SourceWords, WalkError};

/// What every `syntax` adapter implements.
pub(crate) trait SyntaxPort: Send + Sync {
    /// Reads typescript text into the numbered file tree `builder` writes, each node with its role under its parent,
    /// populating `buffers` for the fillers.
    ///
    /// # Errors
    ///
    /// Returns `WalkError` only if the underlying parser adapter fails to run.
    fn read(
        &self,
        text: SyntaxSource<'_>,
        dialect: Dialect,
        builder: &mut FileTreeWriter<'_>,
        wants: Wants,
        buffers: &mut WalkBuffers,
    ) -> Result<(), WalkError>;

    /// Declares identifier classification for source-word screening.
    fn source_words(&self) -> SourceWords;
}
