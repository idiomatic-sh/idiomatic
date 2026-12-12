//! Classification of the parser's typed nodes.

use crate::domain::nodes::types::{Category, Node};

/// Read the ASDL category of a child while walking a relation.
pub(crate) trait NodeCategories {
    /// Return the category used to filter expression children.
    #[must_use = "the caller selects children by category"]
    fn category(&self, node: Node) -> Category;
}
