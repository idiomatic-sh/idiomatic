//! Grammar shared by the provider's tree writer and vocabulary.
use super::types::{Field, Kind, Valueness};
use ryo_language::{FieldCode, NameText, WalkKinds, WalkVocabulary};

/// Grammar policy selected for one provider.
pub(crate) trait Syntax {
    /// The ordered names of all node, token and extra kinds.
    fn names(&self) -> WalkKinds;
    /// Whether a grammar element can supply a JSON value.
    fn is_value(&self, kind: Kind) -> Valueness;
    /// The numeric code written to the file tree.
    fn field_bits(&self, field: Field) -> FieldCode;
    /// The spelling published at this field code.
    fn field_name(&self, field: Field) -> NameText<'static>;
    /// The fields in numeric code order.
    fn fields(&self) -> impl Iterator<Item = Field>;
}

/// Names that the walk advertises to the engine.
pub(crate) trait WalkNames {
    /// Return all names in their file-tree code order.
    fn vocabulary(&self) -> WalkVocabulary;
}
