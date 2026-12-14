//! What the `syntax` port asks of the outside: Markdown text in, the file tree of its syntax tree out.

use super::types::SyntaxSource;
use crate::domain::file_view::types::{Decodings, WalkBuffers};
use ryo_language::FileTreeWriter;

/// What every `syntax` adapter implements.
pub(crate) trait SyntaxOutboundPort<I: ryo_language::Instruments>: Send + Sync {
    /// Reads Markdown text into the file tree `builder` builds, numbered as the walk numbers it;
    /// `decodings` and `walk` are reused per-worker buffers.
    fn read(
        &self,
        text: SyntaxSource<'_>,
        decodings: &mut Decodings,
        walk: &mut WalkBuffers,
        builder: &mut FileTreeWriter<'_, I>,
    );
}
