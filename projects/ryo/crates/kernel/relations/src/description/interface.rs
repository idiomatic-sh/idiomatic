//! Service contract for querying structural capability masks and field multiplicities.

use super::types::{
    FieldCode, FieldMultiplicity, MultiValuedFields, PropertySupport, SyntaxProperty,
    SyntaxPropertyMask,
};

/// Structural capability query contract.
pub trait DescriptionServicePort: Send + Sync {
    /// Query whether `property` is enabled in `mask`.
    fn property_support(
        &self,
        mask: SyntaxPropertyMask,
        property: SyntaxProperty,
    ) -> PropertySupport;

    /// Query the multiplicity classification of `field` in `fields`.
    fn field_multiplicity(&self, fields: MultiValuedFields, field: FieldCode) -> FieldMultiplicity;
}
