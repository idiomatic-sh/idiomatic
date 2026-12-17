//! Behavioral proof that dropping `KeptIndexes` recycles built index buffers to the worker's index lookup.
use super::types::KeptIndexes;
use crate::tables::concepts::kept_indexes::interface::KeptIndexesServicePort as _;
use ryo_table::row_lookup::types::IndexKey;
use ryo_table::table::schema::ColumnNumber;
use ryo_table::table::types::Count;
use std::cell::OnceCell;

#[test]
fn dropping_kept_indexes_returns_buffers_to_room_spare() {
    let indexes = crate::tables::types_test::indexes();
    {
        let mut kept = KeptIndexes {
            slots: vec![OnceCell::new()],
        };
        let built = indexes.get_or_build(&kept, ColumnNumber::from(0_u32), {
            [IndexKey::from(1_u64), IndexKey::from(2_u64)].into_iter()
        });
        assert_eq!(
            indexes
                .rows_for(built.expect("first index"), 1_u64.into())
                .0,
            &[0.into()]
        );
        indexes.recycle(&mut kept);
        assert!(kept.slots[0].get().is_none());
    }
    let next = indexes.new_kept(Count::from(1));
    let rebuilt = indexes.get_or_build(&next, ColumnNumber::from(0_u32), {
        [IndexKey::from(1_u64), IndexKey::from(2_u64)].into_iter()
    });
    assert_eq!(
        indexes
            .rows_for(rebuilt.expect("second index"), 2_u64.into())
            .0,
        &[1.into()]
    );
}
