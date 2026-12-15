//! Unit tests for `DistinctKeys` cursor state and cloning.

use super::types::{DistinctKeys, DistinctKeysStorage};
use ryo_table::table::types::CellWord;
use ryo_table::table::types::Count;

#[test]
fn distinct_keys_clone_keeps_independent_cursor() {
    let mut keys = DistinctKeys::from_storage(DistinctKeysStorage::Sequence {
        base: CellWord::from(10_u64),
        len: Count::from(3),
    });
    assert_eq!(keys.position, Count::from(0));
    assert_eq!(keys.next(), Some(CellWord::from(10_u64)));
    let cloned = keys.clone();
    assert_eq!(cloned.position, Count::from(1));
    assert!(matches!(
        &cloned.storage,
        DistinctKeysStorage::Sequence { .. }
    ));
}
