//! The projection must remap live columns and reject absent ordinals.
use crate::scan::service_test as wiring;
use crate::screen::concepts::column_mapping::interface::ColumnMappingServicePort;
use instrumentation::Off;
use ryo_table::table::schema::ColumnNumber;
#[test]
fn ordinals_follow_the_configured_catalog() {
    check(&super::super::super::factory::new(
        wiring::relations(Off),
        crate::scan::service_test::test_catalog(),
        Off,
    ));
}
fn check(service: &impl ColumnMappingServicePort) {
    let first = ColumnNumber::from(0_u32);
    let last = ColumnNumber::from(4_u32);
    let shuffled = [last, first];
    assert_eq!(
        Option::<ColumnNumber>::from(service.physical_column(&shuffled, first)),
        Some(last)
    );
    assert_eq!(
        Option::<ColumnNumber>::from(service.physical_column(&shuffled, last)),
        None
    );
    assert_eq!(
        Option::<ColumnNumber>::from(service.physical_column(&[], last)),
        Some(last)
    );
}
