//! Grammar services for the TOML walk and its readers.
use super::types::{Field, Kind};
use ryo_language::{
    FieldCode, KindBits, NameText, TextCarriage, ValueKind, WalkKinds, WalkVocabulary,
};

/// Classify values during document and relation projection.
pub(crate) trait Values {
    /// Classify an element, if it denotes a value.
    fn value_kind(&self, kind: Kind) -> Option<ValueKind>;
}

/// Assign fields when writing the numbered syntax tree.
pub(crate) trait Syntax {
    /// Number of a role in the element table.
    fn field_bits(&self, field: Field) -> FieldCode;
    /// The role of an element within a parent construct.
    fn field_between(&self, parent: Kind, element: Kind) -> Field;
}

/// Names in grammar order for a provider.
pub(crate) trait Vocabulary {
    /// Grammar names by kind code.
    fn names(&self) -> WalkKinds;
    /// Every field in numeric order.
    fn fields(&self) -> impl Iterator<Item = Field>;
    /// Public name of a role.
    fn field_name(&self, field: Field) -> NameText<'static>;
    /// Whether the kind carries its written text.
    fn spells(&self, kind: KindBits) -> TextCarriage;
}

/// The walk's vocabulary and text policy.
pub(crate) trait WalkNames {
    /// Grammar that provides the names.
    type Grammar: Vocabulary;
    /// Access the provider's grammar.
    fn grammar(&self) -> &Self::Grammar;
    /// Assemble names for the engine.
    fn vocabulary(&self) -> WalkVocabulary;
}
