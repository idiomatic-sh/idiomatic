//! Public contract proof for the description capability service.
use instrumentation::Off;
use ryo_relations::description::interface::DescriptionServicePort as _;
use ryo_relations::description::types::{
    FieldCode, FieldMultiplicity, MultiValuedFields, PropertySupport, SyntaxProperty,
    SyntaxPropertyMask,
};

#[test]
fn public_contract() {
    let service = ryo_relations::factory::new(Off);
    let mask = SyntaxPropertyMask::EMPTY | SyntaxProperty::StaticName;
    assert_eq!(
        service.property_support(mask, SyntaxProperty::StaticName),
        PropertySupport::Supported
    );
    let fields = MultiValuedFields::EMPTY | FieldCode::from(2_u16);
    assert_eq!(
        service.field_multiplicity(fields, FieldCode::from(2_u16)),
        FieldMultiplicity::Multiple
    );
}
