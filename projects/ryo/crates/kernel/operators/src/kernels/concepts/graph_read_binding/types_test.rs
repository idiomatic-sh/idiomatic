//! Alternate readers can provide arbitrary key widths in declaration order.
use super::types::GraphKeys;
use ryo_table::table::schema::ColumnNumber;
#[test]
fn supplied_keys_retain_duplicates_and_order_beyond_inline_width() {
    let keys = [5, 0, 1, 5, 2, 3].map(ColumnNumber::from);
    assert_eq!(GraphKeys::from(keys.to_vec()).0.as_ref(), keys);
    assert_eq!(GraphKeys::from(Vec::<ColumnNumber>::new()).0.as_ref(), []);
}
