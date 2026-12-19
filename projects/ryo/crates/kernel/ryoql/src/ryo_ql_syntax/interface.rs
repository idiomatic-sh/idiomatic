//! Grammar and source bundle contract.
use super::errors::SyntaxError;
use super::schema::RyoQlQuery;

use crate::program::types::FragmentProgram;
use crate::program::types::ParsedQueryBundle;
use crate::program::types::WrittenProgram;
use crate::query_tokens::types::{QuerySourceId, QueryView};
/// Read source documents while retaining the original byte offsets.
pub trait RyoQlSyntaxServicePort: Send + Sync {
    /// Parse a standalone root.
    ///
    /// # Errors
    ///
    /// Returns a syntax refusal with the byte range that failed to parse.
    fn read(&self, text: QueryView<'_>) -> Result<WrittenProgram, SyntaxError>;
    /// Parse every named document in the bundle.
    ///
    /// # Errors
    ///
    /// Identifies the first unreadable root or fragment by its original source id and byte offset.
    fn read_bundle(&self, bundle: &RyoQlQuery) -> Result<ParsedQueryBundle, SyntaxError>;
    /// Parse one fragment, locating a refusal in its named document.
    ///
    /// # Errors
    ///
    /// Returns the fragment id and the byte offset of the parser failure.
    fn read_fragment(
        &self,
        source_id: &QuerySourceId,
        text: QueryView<'_>,
    ) -> Result<FragmentProgram, SyntaxError>;
    /// Parse only the bundle root, locating errors in that root.
    ///
    /// # Errors
    ///
    /// Returns a located syntax refusal in the named root.
    fn read_root(&self, bundle: &RyoQlQuery) -> Result<WrittenProgram, SyntaxError>;
}
