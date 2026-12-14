//! The parser worker lends its configured adapter to one engine writer at a time.

pub(crate) mod adapters;

#[cfg(test)]
pub(crate) mod fixtures;

use ryo_language::{FileTreeWriter, Instruments, WalkRequest};

/// The selected parser, shared across files in a worker.
pub(crate) trait SyntaxFactoryServicePort<I: Instruments>:
    Sized + Send + Sync + 'static
{
    /// File data retained between sessions on this worker.
    type Model: Default;
    /// Bind the engine's writer at the same boundary as the walk visitor.
    type Reader<'a, 'tree: 'a>: SyntaxOutboundPort<Model = Self::Model>
        + From<(&'a Self, &'a mut FileTreeWriter<'tree, I>)>;
}

/// A parser session already bound to its output tree.
pub(crate) trait SyntaxOutboundPort {
    /// Reusable storage owned by the engine for this worker.
    type Model;
    /// Write the syntax tree and decoded strings for one file.
    fn read(&mut self, request: &WalkRequest<'_>, model: &mut Self::Model);
}
