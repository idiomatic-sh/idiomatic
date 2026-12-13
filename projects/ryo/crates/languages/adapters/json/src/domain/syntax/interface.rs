//! Grammar shared by the provider's tree writer and vocabulary.
use super::types::{Field, Kind, Valueness};
use ryo_language::{FieldCode, NameText, WalkKinds, WalkVocabulary};

/// Grammar policy selected for one provider.
pub(crate) trait Syntax {
    /// Return the generated kind names at their fixed `kind_bits` positions.
    /// Field selection must preserve this shared encoding for readers and writers.
    fn names(&self) -> WalkKinds;
    /// Whether a grammar element can supply a JSON value.
    fn is_value(&self, kind: Kind) -> Valueness;
    /// The numeric code written to the file tree.
    fn field_bits(&self, field: Field) -> FieldCode;
    /// The spelling published at this field code.
    fn field_name(&self, field: Field) -> NameText<'static>;
}

/// Names that the walk advertises to the engine.
pub(crate) trait WalkNames {
    /// Return all names in their file-tree code order.
    fn vocabulary(&self) -> WalkVocabulary;
}
