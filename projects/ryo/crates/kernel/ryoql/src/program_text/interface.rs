//! Read written documents and expand syntax paths.
use crate::program::types::{FragmentProgram, WrittenProgram};
use crate::ryo_ql_syntax::errors::SyntaxError;
use crate::ryo_ql_syntax::types::QueryView;

/// Read written documents and expand syntax paths.
pub(crate) trait ProgramGrammar<Cursor, Fault>: ReadDocuments {
    /// The whole text: lines until the end, put together as parameters, steps and the one `emit`.
    fn program(&self, input: &mut Cursor) -> Result<WrittenProgram, Fault>;
    /// A fragment module document: signature, steps and the one returned step.
    fn fragment_program(&self, input: &mut Cursor) -> Result<FragmentProgram, Fault>;
}
/// Read and expand a complete source document.
pub trait ReadDocuments: Send + Sync {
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
