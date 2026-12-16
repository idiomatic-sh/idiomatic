//! Alternate readers can provide arbitrary key widths in declaration order.
use super::types::GraphKeys;
use ryo_table::table::schema::ColumnNumber;

#[test]
fn supplied_keys_retain_duplicates_and_order_beyond_inline_width() {
    let keys = [5, 0, 1, 5, 2, 3].map(ColumnNumber::from);
    let owned = keys.to_vec();
    let allocation = owned.as_ptr();
    let shared = GraphKeys::from(owned);
    assert_eq!(shared.as_ref(), keys);
    assert_eq!(shared.as_ref().as_ptr(), allocation);
    assert_eq!(GraphKeys::from(Vec::<ColumnNumber>::new()).as_ref(), []);
}
