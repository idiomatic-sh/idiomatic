//! Contract for classifying Rust syntax kinds into grammar categories and kind-determined roles.

use super::types::{Category, Field};
use crate::domain::syntax::types::Kind;

/// Operations mapping Rust syntax kinds to categories and default field roles.
pub(crate) trait Labels {
    /// Classifies `element` into its broad syntactic category.
    fn category(&self, element: Kind) -> Category;

    /// Returns the role a token plays under `parent_kind`, or `Field::None`.
    fn token_role(&self, parent_kind: Kind, element: Kind) -> Field;

    /// Returns the role a node takes from its own kind alone, or `Field::None`.
    fn kind_role(&self, element: Kind) -> Field;
}
