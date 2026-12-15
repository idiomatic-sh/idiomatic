//! Bind the selected inputs to the `tree_sitter_go` syntax adapter.
use super::adapter::SyntaxTreeSitterGoAdapter;
use crate::domain::grammar::interface::GrammarAssemblyServicePort;
use crate::domain::pieces::interface::PieceOrderingServicePort;
use crate::domain::tree_shapes::interface::TreeShapesServicePort;
use ryo_language::walk::interface::SyntaxOutboundPort;
use ryo_language::{Instruments, Trees, WalkScratch};

/// Build the parser behind the syntax port.
#[must_use = "returns the tree-sitter-go syntax adapter"]
pub(crate) fn new<I>(
    instruments: I,
    source: impl Trees + Send + Sync + 'static,
    grammar: impl GrammarAssemblyServicePort + Send + Sync + 'static,
    shapes: impl TreeShapesServicePort + Send + Sync + 'static,
    order: impl PieceOrderingServicePort + Send + Sync + 'static,
) -> impl SyntaxOutboundPort<I, Scratch: WalkScratch>
where
    I: Instruments,
{
    SyntaxTreeSitterGoAdapter::new(instruments, source, grammar, shapes, order)
}
