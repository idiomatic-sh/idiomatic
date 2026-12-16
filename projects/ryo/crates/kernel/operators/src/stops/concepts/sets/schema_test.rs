//! Native column mappings.
use super::schema::Projection;
use ryo_table::table::schema::ColumnNumber;

#[test]
fn physical_column_maps_projected_and_identity_columns() {
    assert_eq!(
        Option::<ColumnNumber>::from(Projection(&[], ColumnNumber::from(3_u32))),
        Some(ColumnNumber::from(3_u32))
    );
    let projected = [ColumnNumber::from(1_u32), ColumnNumber::from(3_u32)];
    assert_eq!(
        Option::<ColumnNumber>::from(Projection(&projected, ColumnNumber::from(1_u32))),
        Some(ColumnNumber::from(3_u32))
    );
    assert_eq!(
        Option::<ColumnNumber>::from(Projection(&projected, ColumnNumber::from(2_u32))),
        None
    );
}
