//! Grammar services for the TOML walk and its readers.
use super::types::{Field, Kind};
use ryo_language::{
    FieldCode, KindBits, NameText, TextCarriage, ValueKind, WalkKinds, WalkVocabulary,
};

/// Classify values during tree writing, document traversal and relation projection.
pub(crate) trait Values {
    /// Classify an element, if it denotes a value.
    #[must_use = "returns the TOML value kind for a syntax element kind"]
    fn value_kind(&self, kind: Kind) -> Option<ValueKind>;
}

/// TOML roles derived from the same value classifier that reads the resulting tree.
pub(crate) trait TomlFieldRoles: Values {
    /// The role of an element within a parent construct.
    #[must_use = "returns the child role under the parent kind"]
    fn field_between(&self, parent: Kind, element: Kind) -> Field;
}

/// Assign fields when writing the numbered syntax tree.
pub(crate) trait Syntax: TomlFieldRoles {
    /// Number of a role in the element table.
    #[must_use = "returns the numeric field code for a TOML role"]
    fn field_bits(&self, field: Field) -> FieldCode;
}

/// Names in grammar order for a provider.
pub(crate) trait Vocabulary: Syntax {
    /// Return the generated kind names at their fixed `kind_bits` positions.
    /// Field selection must preserve this shared encoding for readers and writers.
    fn names(&self) -> WalkKinds;
    /// Public name of a role.
    #[must_use = "returns the kebab-case name for a TOML field role"]
    fn field_name(&self, field: Field) -> NameText<'static>;
}

/// The walk's vocabulary and text policy.
pub(crate) trait WalkNames {
    /// Whether the grammar kind carries its written text.
    fn spells(&self, kind: KindBits) -> TextCarriage;
    /// Assemble names for the engine.
    fn vocabulary(&self) -> WalkVocabulary;
}
