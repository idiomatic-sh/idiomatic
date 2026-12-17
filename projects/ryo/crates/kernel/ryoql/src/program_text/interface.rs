//! Read written documents and expand syntax paths.
use crate::program::types::FragmentProgram;
use crate::program::types::WrittenProgram;
use crate::query_tokens::types::QueryView;
use crate::ryo_ql_syntax::errors::SyntaxError;

/// Read and expand a complete source document.
pub trait ProgramTextServicePort: Send + Sync {
    /// Read a standalone program.
    ///
    /// # Errors
    ///
    /// Reports an invalid program or syntax path at its original byte offsets.
    fn read_program(&self, text: QueryView<'_>) -> Result<WrittenProgram, SyntaxError>;
    /// Read a fragment before the syntax layer attaches the source id.
    ///
    /// # Errors
    ///
    /// Reports an invalid module or syntax path at its original byte offsets.
    fn read_module(&self, text: QueryView<'_>) -> Result<FragmentProgram, SyntaxError>;
}
