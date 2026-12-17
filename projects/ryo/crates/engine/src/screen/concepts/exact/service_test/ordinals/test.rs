//! The projection must remap live columns and reject absent ordinals.
use crate::screen::concepts::column_mapping::interface::ColumnMappingServicePort;
use instrumentation::Off;
use ryo_relations::CatalogService;
use ryo_table::table::schema::ColumnNumber;
#[test]
fn ordinals_follow_the_configured_catalog() {
    check(&super::super::super::factory::new(
        CatalogService,
        crate::scan::service_test::test_catalog(),
        Off,
    ));
}
fn check(service: &impl ColumnMappingServicePort) {
    let first = ColumnNumber::from(0_u32);
    let last = ColumnNumber::from(4_u32);
    let shuffled = [last, first];
    assert_eq!(
        Option::from(service.physical_column(&shuffled, first)),
        Some(last)
    );
    assert_eq!(Option::from(service.physical_column(&shuffled, last)), None);
    assert_eq!(Option::from(service.physical_column(&[], last)), Some(last));
}
