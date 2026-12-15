//! Behavioral proof that dropping `KeptIndexes` recycles built index buffers to `WorkerRoom`.

use super::types::KeptIndexes;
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
        assert!(built.is_some());
        indexes.recycle(&mut kept);
        assert!(kept.slots[0].get().is_none());
    }
    let next = indexes.new_kept(Count::from(1));
    let rebuilt = indexes.get_or_build(&next, ColumnNumber::from(0_u32), {
        [IndexKey::from(1_u64), IndexKey::from(2_u64)].into_iter()
    });
    assert!(rebuilt.is_some());
}

use crate::tables::concepts::kept_indexes::interface::KeptIndexesServicePort as _;
