//! Contract for classifying Rust syntax kinds into grammar categories and kind-determined roles.

use super::types::{Category, Field};
use crate::domain::syntax::types::Kind;

/// Operations mapping Rust syntax kinds to categories and default field roles.
pub(crate) trait Labels {
    /// The ordered field vocabulary bound to one worker.
    type Vocabulary<'i, I: ryo_language::Instruments + 'i>: Vocabulary;
    /// Bind the vocabulary to the requesting walk.
    fn vocabulary<'i, I>(&self, instruments: &'i I) -> Self::Vocabulary<'i, I>
    where
        I: ryo_language::Instruments;

    /// Kebab-case vocabulary name for a field.
    fn field_name(&self, field: Field) -> ryo_language::NameText<'static>;

    /// Classifies `element` into its broad syntactic category.
    fn category(&self, element: Kind) -> Category;

    /// Returns the role a token plays under `parent_kind`, or `Field::None`.
    fn token_role(&self, parent_kind: Kind, element: Kind) -> Field;

    /// Returns the role a node takes from its own kind alone, or `Field::None`.
    fn kind_role(&self, element: Kind) -> Field;
}

/// Publish the name for each field code in the grammar.
pub(crate) trait Vocabulary {
    /// Return every Rust field name in ascending field code order.
    fn names(&self) -> ryo_language::FieldNames;
}
