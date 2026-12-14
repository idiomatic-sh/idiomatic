//! Bind the selected inputs to the `tree_sitter_go` syntax adapter.

use crate::outbound::syntax::interface::SyntaxOutboundPort;

/// Build the parser behind the syntax port.
#[must_use = "returns the tree-sitter-go syntax adapter"]
pub(crate) fn new<I>(
    instruments: I,
    source: impl ryo_language::Trees + Send + Sync,
    grammar: impl crate::domain::grammar::interface::GrammarAssemblyServicePort + Send + Sync,
    shapes: impl crate::domain::tree_shapes::interface::TreeShapesServicePort + Send + Sync,
    order: impl crate::domain::pieces::interface::PieceOrderingServicePort + Send + Sync,
) -> impl SyntaxOutboundPort
where
    I: ryo_language::Instruments,
{
    super::adapter::SyntaxTreeSitterGoAdapter::new(instruments, source, grammar, shapes, order)
}
