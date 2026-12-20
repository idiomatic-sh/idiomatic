//! The `shape_facts` concept's interface.
use super::types::ShapeBuild;
use crate::domain::expression_shapes::types::ShapeTokenMatch;
use crate::domain::node::types::SyntaxFile;
use crate::domain::tokens::types::Token;

/// The `shape_facts` concept interface.
pub(crate) trait ShapeFactsServicePort {
    /// The name or operator that contributes to an expression key, if any.
    fn shape_token(&self, token: Token) -> ShapeTokenMatch;

    /// Finds the shape of every node of `file`, by node id: one pass from the last node to the first, so a child's class is known
    /// before the shape of what holds it is asked.
    fn shapes(&self, file: &SyntaxFile<'_>, build: &mut ShapeBuild<'_>);
}
