//! Reads one file through a parser already bound to its output and workspace.
use crate::connection::errors::WalkError;
use crate::connection::types::WalkRequest;
/// Reads one file through a parser already bound to its output and workspace.
pub trait SyntaxReadServicePort {
    /// Write syntax events and recoverable diagnostics for this request.
    ///
    /// # Errors
    ///
    /// Return a walk failure if no usable file tree can be produced.
    fn read(&mut self, request: &WalkRequest<'_>) -> Result<(), WalkError>;
}
