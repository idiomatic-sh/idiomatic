//! Builds the syntax adapters, one function each. Every dependency arrives as a
//! parameter from the edge that composes. A factory builds nothing else, chooses nothing, and is called
//! only by an edge.

/// The `tree_sitter_go` syntax adapter: the parser library the language reads with.
#[must_use = "returns the tree-sitter-go syntax adapter"]
pub(crate) fn tree_sitter_go<I>(
    instruments: I,
    assembler: impl crate::domain::grammar::interface::AssembleGrammar + Send + Sync,
    shapes: impl crate::domain::tree_shapes::interface::TreeShapes + Send + Sync,
    order: impl crate::domain::pieces::interface::ArrangePieces + Send + Sync,
) -> impl crate::outbound::syntax::interface::SyntaxPort
where
    I: ryo_language::Instruments,
{
    super::adapters::tree_sitter_go::adapter::SyntaxTreeSitterGoAdapter {
        instruments,
        assembler,
        shapes,
        order,
    }
}
