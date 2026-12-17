//! A syntax worker ties its parser to a private reader for one borrowed output.
use crate::walk::concepts::syntax_read::interface::SyntaxReadServicePort;
use instrumentation::Instruments;
use ryo_tree::tree_read::interface::TreeReadServicePort;
/// The parser selected at registration. Its per-file reader borrows this worker,
/// the engine writer and only the parser's reusable buffers.
pub trait SyntaxOutboundPort<I: Instruments>: Sized + Send + Sync + 'static {
    /// Private parser buffers kept across files by the owning worker.
    type Scratch: Default + 'static;
    /// The writer and scratch stay borrowed until this reader is dropped.
    type Reader<'a, Tree: TreeReadServicePort>: SyntaxReadServicePort
        + From<(&'a Self, &'a mut Tree, &'a mut Self::Scratch)>;
}

/// Zero storage for providers without retained parser scratch.
#[derive(Clone, Copy, Debug, Default)]
pub struct EmptyScratchReader;
