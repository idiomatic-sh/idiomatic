//! Classification of the parser's typed nodes.

use crate::domain::node_projection::types::SyntaxFile;
use crate::domain::nodes::types::{Category, Node};
use ryo_language::Position;

/// Read the ASDL category of a child while walking a relation.
pub(crate) trait NodeCategories {
    /// Return the category used to filter expression children.
    #[must_use = "the caller selects children by category"]
    fn category(&self, node: Node) -> Category;
    /// The expressions that are children of the node `id`, in the order the table lists them: the first is what `nth(.., 0)` named
    /// in the element table.
    fn expressions_of(
        &self,
        file: &SyntaxFile<'_, impl ryo_language::Instruments>,
        id: Position,
    ) -> impl Iterator<Item = Position>;
}
