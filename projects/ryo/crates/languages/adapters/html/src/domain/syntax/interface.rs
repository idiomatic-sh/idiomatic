//! Grammar readers used by the walk and parser.

use super::types::Reference;
use super::types::{Field, Kind, Property};
use crate::domain::nodes::types::Node;
use ryo_language::NameText;
use ryo_language::{FieldCode, PropertyId};

/// Grammar vocabulary and coverage for a linked worker.
pub(crate) trait Syntax {
    /// Classify the finished tree from its parser diagnostic count.
    fn completeness(&self, errors: ryo_language::Count) -> ryo_language::FileCompleteness;
    /// Grammar names in numeric order.
    fn names(&self) -> ryo_language::WalkKinds;
    /// Published spelling of one field.
    fn field_name(&self, field: Field) -> NameText<'static>;
    /// Fields in numeric order.
    fn fields(&self) -> impl Iterator<Item = Field>;
    /// Whether a grammar kind carries text.
    fn spells(&self, kind: ryo_language::KindBits) -> ryo_language::TextCarriage;
}

/// Complete vocabulary exposed by the walk.
pub(crate) trait WalkNames {
    /// Reader used for element and file classification.
    type Grammar: Syntax;
    /// The bound reader.
    fn grammar(&self) -> &Self::Grammar;
    /// Kind, field and fixed names for registration.
    fn vocabulary(&self) -> ryo_language::WalkVocabulary;
}

/// URL classification shared by DOM writing and reference reads.
pub(crate) trait Attributes {
    /// Whether the attribute `attribute` of the element `element`, each given as its namespace then its local name, holds a URL: the
    /// attributes HTML defines as URLs, and an SVG `href`.
    #[must_use = "returns whether the attribute holds a URL reference"]
    fn url_valued(&self, element: [NameText<'_>; 2], attribute: [NameText<'_>; 2]) -> Reference;
}

/// Encoding of property keys and field roles in the DOM tree.
pub(crate) trait Properties {
    /// The numeric role stored in the file tree.
    fn field_bits(&self, field: Field) -> FieldCode;
    /// The property key shared by DOM writers and readers.
    fn property_id(&self, property: Property) -> PropertyId;
    /// The node used to represent a scalar property.
    fn property_node(&self, property: Property) -> Node;
    /// The role of a node in its parent.
    fn field_of_kind(&self, kind: Kind) -> Field;
}
