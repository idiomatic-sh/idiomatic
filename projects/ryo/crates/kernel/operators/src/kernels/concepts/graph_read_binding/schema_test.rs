//! Alternate readers can provide arbitrary key widths in declaration order.
use super::schema::GraphColumn;
use super::types::GraphKeys;
use crate::test_dispatch;
use ryo_table::table::errors::TableError;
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

#[test]
fn resolves_named_columns_and_preserves_the_missing_name_and_shape() {
    let shape = test_dispatch::numeric_shape(3);
    let column = GraphColumn::try_from((&shape, &"2".to_owned().into())).unwrap();
    assert_eq!(ColumnNumber::from(column), 2.into());
    let missing = "absent".to_owned().into();
    assert_eq!(
        GraphColumn::try_from((&shape, &missing)).err(),
        Some(TableError::NoSuchColumn {
            name: missing,
            shape
        }),
    );
}
