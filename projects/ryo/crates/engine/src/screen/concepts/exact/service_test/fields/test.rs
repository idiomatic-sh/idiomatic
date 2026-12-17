//! Only location-bearing cell kinds are exact fields.
use crate::scan::service_test as wiring;
use crate::screen::concepts::column_mapping::interface::ClassifyFieldServicePort;
use crate::screen::concepts::exact::types::ExactField;
use crate::screen::types::LocationColumn;
use instrumentation::Off;
use ryo_table::table::types::CellKind;
#[test]
fn fields_follow_the_configured_catalog() {
    check(&super::super::super::factory::new(
        wiring::relations(Off),
        crate::scan::service_test::test_catalog(),
        Off,
    ));
}
fn check(service: &impl ClassifyFieldServicePort) {
    assert_eq!(
        service.field_from_kind(CellKind::Span),
        ExactField::Location(LocationColumn::Span)
    );
    assert_eq!(service.field_from_kind(CellKind::Number), ExactField::Other);
}
