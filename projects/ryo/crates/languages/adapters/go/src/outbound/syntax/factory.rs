//! Builds the syntax adapters, one function each. Every dependency arrives as a
//! parameter from the edge that composes. A factory builds nothing else, chooses nothing, and is called
//! only by an edge.

/// The `tree_sitter_go` syntax adapter: the parser library the language reads with.
#[must_use = "returns the tree-sitter-go syntax adapter"]
pub(crate) fn tree_sitter_go<I>(
    instruments: I,
    source: impl ryo_language::Trees + Send + Sync,
    assembler: impl crate::domain::grammar::interface::Grammar + Send + Sync,
    shapes: impl crate::domain::tree_shapes::interface::TreeShapes + Send + Sync,
    order: impl crate::domain::pieces::interface::Pieces + Send + Sync,
) -> impl crate::outbound::syntax::interface::SyntaxOutboundPort
where
    I: ryo_language::Instruments,
{
    super::adapters::tree_sitter_go::adapter::SyntaxTreeSitterGoAdapter {
        instruments,
        source,
        assembler,
        shapes,
        order,
    }
}
