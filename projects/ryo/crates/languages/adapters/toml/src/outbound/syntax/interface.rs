//! What the `syntax` port asks of the outside: TOML text in, the file tree of its syntax tree out.

use super::types::{DecodeRequest, SyntaxSource};
use crate::domain::file_view::types::{Decodings, ParserScratch};
use ryo_language::{FileTreeWriter, WalkError};

/// What every `syntax` adapter implements.
pub(crate) trait SyntaxPort: Send + Sync {
    /// Reads TOML text into `builder`, numbered as the walk numbers it. `values` says whether a relation reads
    /// the decoded keys and scalars, which `decodings` then carries.
    ///
    /// # Errors
    ///
    /// Returns `WalkError::Library` if the underlying parser adapter fails to read the input.
    fn read(
        &self,
        text: SyntaxSource<'_>,
        values: DecodeRequest,
        decodings: &mut Decodings,
        scratch: &mut ParserScratch,
        builder: &mut FileTreeWriter<'_>,
    ) -> Result<(), WalkError>;
}
