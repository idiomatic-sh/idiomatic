//! What the `syntax` port asks of the outside: TOML text in, the file tree of its syntax tree out.

use super::types::SyntaxSource;
use crate::domain::file_view::types::{Decodings, ParserScratch};
use ryo_language::{FileTreeWriter, WalkError};

/// What every `syntax` adapter implements.
pub(crate) trait SyntaxOutboundPort<I: ryo_language::Instruments>: Send + Sync {
    /// Reads TOML text into `builder`, numbered as the walk numbers it, recording decoded keys and
    /// scalars into `decodings`.
    ///
    /// # Errors
    ///
    /// Returns `WalkError::Library` if the underlying parser adapter fails to read the input.
    fn read(
        &self,
        text: SyntaxSource<'_>,
        decodings: &mut Decodings,
        scratch: &mut ParserScratch,
        builder: &mut FileTreeWriter<'_, I>,
    ) -> Result<(), WalkError>;
}
