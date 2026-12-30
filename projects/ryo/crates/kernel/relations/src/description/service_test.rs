//! Unit proofs for `DescriptionServicePort` capability and multiplicity lookups.

use super::interface::DescriptionServicePort;
use super::types::{
    FieldCode, FieldMultiplicity, MultiValuedFields, PropertySupport, SyntaxProperty,
    SyntaxPropertyMask,
};
use instrumentation::Off;

/// Verify the description service contract against an injected implementation.
fn check(service: &impl DescriptionServicePort) {
    let mask = SyntaxPropertyMask::EMPTY | SyntaxProperty::StaticName;
    assert_eq!(
        service.property_support(mask, SyntaxProperty::StaticName),
        PropertySupport::Supported
    );
    assert_eq!(
        service.property_support(mask, SyntaxProperty::RangeStart),
        PropertySupport::Unsupported
    );

    let fields = MultiValuedFields::EMPTY | FieldCode::from(4_u16);
    assert_eq!(
        service.field_multiplicity(fields, FieldCode::from(4_u16)),
        FieldMultiplicity::Multiple
    );
    assert_eq!(
        service.field_multiplicity(fields, FieldCode::from(1_u16)),
        FieldMultiplicity::Single
    );
}

#[test]
fn queries_property_support_and_field_multiplicity() {
    check(&super::factory::new(Off));
    check(&crate::factory::new(Off));
}
