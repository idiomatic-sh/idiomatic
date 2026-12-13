//! Syntax classification used by expression row projections.

use super::types::Kind;
use crate::domain::nodes::types::Category;

/// Classify syntax elements using the selected Python grammar.
pub(crate) trait Syntax {
    /// The category of a node, token or extra.
    fn category_of(&self, kind: Kind) -> Category;
}
