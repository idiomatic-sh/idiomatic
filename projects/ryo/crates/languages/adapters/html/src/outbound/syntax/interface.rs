//! What the `syntax` port asks of the outside: html text in, the numbered file tree of its syntax tree out.

use super::types::SyntaxSource;
use ryo_language::{FileTreeWriter, SourcePath, WalkError};

/// What every `syntax` adapter implements.
pub(crate) trait SyntaxOutboundPort: Send + Sync {
    /// Reads html text into the numbered file tree `builder` writes, each node with its role under its parent, and what the library
    /// said of the file. A file with errors still gives the nodes that could be read. What a URL-valued
    /// attribute points at is written on its node as the path of the run it names, resolved against `at`, the file's own path.
    ///
    /// # Errors
    ///
    /// Returns `WalkError::Library` if an adapter fails to read the input.
    fn read(
        &self,
        text: SyntaxSource<'_>,
        at: SourcePath<'_>,
        builder: &mut FileTreeWriter<'_, impl ryo_language::Instruments>,
    ) -> Result<(), WalkError>;
}
