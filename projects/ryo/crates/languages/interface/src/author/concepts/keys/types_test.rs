//! Unit tests for `RetainedKeyIndex` defaults and fields.

use super::types::{KeyState, RetainedKeyIndex, ShapeWord};
use ryo_table::table::types::Position;
use ryo_tree::tree_read::types::KindBits;

#[test]
fn retained_key_index_starts_empty_and_fresh() {
    let mut index = RetainedKeyIndex::<Position, ShapeWord>::default();
    assert!(index.classes.is_empty(), "classes start empty");
    assert!(index.words.is_empty(), "words start empty");
    assert!(index.records.is_empty(), "records start empty");
    assert!(index.buckets.is_empty(), "buckets start empty");
    assert!(index.scratch.is_empty(), "scratch starts empty");
    assert_eq!(index.state, KeyState::Fresh, "index starts fresh");

    index.words.push(ShapeWord::Kind(KindBits::from(1_u16)));
    index.state = KeyState::Complete;
    assert_eq!(index.words.len(), 1_usize, "word mutation persists");
    assert_eq!(index.state, KeyState::Complete, "state update persists");
}
