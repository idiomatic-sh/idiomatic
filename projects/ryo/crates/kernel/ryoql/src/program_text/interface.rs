//! Read written documents and expand syntax paths.
use crate::program::types::{FragmentProgram, WrittenProgram};
use crate::syntax::errors::SyntaxError;
use crate::syntax::types::{QuerySourceId, QueryView};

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
    /// Read a named fragment and locate failures in its source.
    ///
    /// # Errors
    ///
    /// Reports an invalid module or syntax path at its original byte offsets.
    fn read_module(
        &self,
        source_id: &QuerySourceId,
        text: QueryView<'_>,
    ) -> Result<FragmentProgram, SyntaxError>;
}
