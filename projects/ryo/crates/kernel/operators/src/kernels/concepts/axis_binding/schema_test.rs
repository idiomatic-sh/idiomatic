//! Verify that absent readers remain distinct from present empty materializations.
use super::schema::AxisRows;
#[test]
fn a_materialized_empty_domain_is_not_a_native_domain() {
    let empty: &[u32] = &[];
    let materialized = AxisRows::from(Some(empty));
    assert!(matches!(materialized, AxisRows::Materialized([])));
    assert_eq!(Option::from(materialized), Some(empty));
    let native = AxisRows::from(None::<&[u32]>);
    assert!(matches!(native, AxisRows::Native));
    assert_eq!(Option::<&[u32]>::from(native), None);
}
