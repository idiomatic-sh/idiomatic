//! What the `syntax` port asks of the outside: CSS text in, the file tree of its syntax out.

use super::types::SyntaxSource;
use crate::domain::file_view::types::CssScratch;
use ryo_language::{FileTreeWriter, SourcePath};

/// What every `syntax` adapter implements.
pub(crate) trait SyntaxOutboundPort<I: ryo_language::Instruments>: Send + Sync {
    /// Reads CSS text into `builder`, numbered as the walk numbers it, reusing `scratch`; `at` is the file's own path.
    fn read(
        &self,
        text: SyntaxSource<'_>,
        at: SourcePath<'_>,
        scratch: &mut CssScratch,
        builder: &mut FileTreeWriter<'_, I>,
    );
}
