//! What the `syntax` port asks of the outside: go text in, the file tree of its syntax tree out.

use super::types::SyntaxSource;
use ryo_language::{FileTreeWriter, WalkScratch};

/// What every `syntax` adapter implements.
pub(crate) trait SyntaxOutboundPort: Send + Sync {
    /// Per-worker reusable parser and scratch buffers kept across files.
    type Scratch: WalkScratch;

    /// Reads go text into the file tree `builder` builds, numbered as the walk numbers it: the elements with no
    /// field; the walk gives them theirs once the tree is written.
    fn read(
        &self,
        text: SyntaxSource<'_>,
        scratch: &mut Self::Scratch,
        builder: &mut FileTreeWriter<'_, impl ryo_language::Instruments>,
    );
}
