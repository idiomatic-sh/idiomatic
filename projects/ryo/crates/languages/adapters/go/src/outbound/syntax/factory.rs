//! Builds the syntax adapters, one function each. Every dependency arrives as a
//! parameter from the edge that composes. A factory builds nothing else, chooses nothing, and is called
//! only by an edge.

/// The `tree_sitter_go` syntax adapter: the parser library the language reads with.
#[must_use = "returns the tree-sitter-go syntax adapter"]
pub(crate) fn tree_sitter_go<I>(
    instruments: I,
    source: impl ryo_language::Trees + Send + Sync,
    shapes: crate::domain::tree_shapes::service::TreeShapesService<I>,
    order: crate::domain::pieces::types::PieceArranger<I>,
) -> impl crate::outbound::syntax::interface::SyntaxPort
where
    I: ryo_language::Instruments,
{
    super::adapters::tree_sitter_go::adapter::SyntaxTreeSitterGoAdapter {
        instruments,
        source,
        shapes,
        order,
    }
}
