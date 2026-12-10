//! What the `syntax` port asks of the outside: Markdown text in, the file tree of its syntax tree out.

use super::types::SyntaxSource;
use crate::domain::file_view::types::{Decodings, WalkBuffers};
use ryo_language::{FileTreeWriter, SourcePath};

/// What every `syntax` adapter implements.
pub(crate) trait SyntaxPort: Send + Sync {
    /// Reads Markdown text into the file tree `builder` builds, numbered as the walk numbers it;
    /// `at` is the file's own path, and `decodings` / `walk` are reused per-worker buffers.
    fn read(
        &self,
        text: SyntaxSource<'_>,
        at: SourcePath<'_>,
        decodings: &mut Decodings,
        walk: &mut WalkBuffers,
        builder: &mut FileTreeWriter<'_>,
    );
}
