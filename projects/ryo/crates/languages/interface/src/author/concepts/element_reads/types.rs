//! Minimal decoded element-property storage backing `DecodedServicePort`.

use ryo_relations::description::types::PropertyId;
use ryo_table::table::types::{Offset, Position};

/// Scalar property or decoded token value recorded for one element.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct DecodedProperty {
    /// Owning element position.
    pub element: Position,
    /// Property code (`0` for the element's primary decoded value).
    pub property: PropertyId,
    /// Starting byte offset into `Elements::decoded_text`.
    pub from: Offset,
    /// Exclusive ending byte offset into `Elements::decoded_text`.
    pub to: Offset,
}

/// Composite lookup key for binary search over `DecodedProperty` slices.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct ElementPropertyKey {
    /// Owning element position.
    pub element: Position,
    /// Scalar property identifier.
    pub property: PropertyId,
}

/// Decoded token and scalar property buffer carried for element reads.
#[derive(Debug)]
pub struct Elements {
    /// Sorted list of decoded token texts and node properties.
    pub(crate) decoded: Vec<DecodedProperty>,
    /// Shared byte arena for decoded token texts and node properties.
    pub(crate) decoded_text: Vec<u8>,
}

impl Elements {
    /// Create an empty element table.
    #[must_use]
    pub const fn empty() -> Self {
        Self {
            decoded: Vec::new(),
            decoded_text: Vec::new(),
        }
    }
}
