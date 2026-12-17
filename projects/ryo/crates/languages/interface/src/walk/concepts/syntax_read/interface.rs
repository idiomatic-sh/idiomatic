//! Reads one file through a parser already bound to its output and workspace.
use crate::connection::errors::WalkError;
use crate::connection::types::WalkRequest;
use instrumentation::Instruments;
use ryo_tree::tree_read::interface::TreeReadServicePort;
/// The parser selected at registration. Its per-file reader borrows this worker,
/// the engine writer and only the parser's reusable buffers.
pub trait SyntaxReadServicePort<I: Instruments>: Sized + Send + Sync + 'static {
    /// Private parser buffers kept across files by the owning worker.
    type Scratch: Default + 'static;
    /// Allocate scratch for an independent reader.
    fn scratch(&self)->Self::Scratch;
    /// The writer and scratch stay borrowed until this reader is dropped.
    type Reader<'a, Tree: TreeReadServicePort>: ReadServicePort
        + From<(&'a Self, &'a mut Tree, &'a mut Self::Scratch)>;
}

/// Reads one file through a parser already bound to its output and workspace.
pub trait ReadServicePort {
    /// Write syntax events and recoverable diagnostics for this request.
    ///
    /// # Errors
    ///
    /// Return a walk failure if no usable file tree can be produced.
    fn read(&mut self, request: &WalkRequest<'_>) -> Result<(), WalkError>;
}
