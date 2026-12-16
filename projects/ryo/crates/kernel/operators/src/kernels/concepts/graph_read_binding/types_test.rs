//! A bound cursor set retains the live prefix of the inline storage.
use super::types::GraphKeys;
use crate::kernels::concepts::columns::schema::{BoundCursors, INLINE_COLUMNS};
use ryo_table::table::schema::ColumnNumber;

#[test]
fn only_bound_keys_are_visible_in_the_inline_result() {
    let mut slots = [ColumnNumber::from(0); INLINE_COLUMNS];
    slots[0] = 3.into();
    let keys = GraphKeys::from(BoundCursors::Short {
        slots,
        width: 1.into(),
    });
    assert_eq!(keys.as_ref(), [ColumnNumber::from(3)]);
    assert!(
        GraphKeys::from(BoundCursors::<ColumnNumber>::Empty)
            .as_ref()
            .is_empty()
    );
}
