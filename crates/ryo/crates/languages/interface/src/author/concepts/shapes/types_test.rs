//! Unit tests for `ShapeIndex`, `ShapeClasses`, and `ShapeKey` accessors and growth state.

use super::types::{KeyGrowth, ShapeClasses, ShapeIndex, ShapeKey};
use crate::author::concepts::keys::types::{KeyState, ShapeWord};
use ryo_tree::KindBits;

#[test]
fn shape_index_exposes_mutable_and_borrowed_views() {
    let mut index = ShapeIndex::default();
    index.get_mut().storage_mut().state = KeyState::Complete;
    let classes = ShapeClasses::from_ref(index.cell().borrow());
    assert_eq!(
        classes.index().storage().state,
        KeyState::Complete,
        "ShapeClasses borrows the updated key index"
    );
}

#[test]
fn shape_key_tracks_growth_and_mutates_index() {
    let mut index = ShapeIndex::default();
    let mut key = ShapeKey::new(index.get_mut());
    assert_eq!(
        key.growth(),
        KeyGrowth::Whole,
        "fresh ShapeKey begins with Whole growth"
    );
    key.index_mut()
        .storage_mut()
        .scratch
        .push(ShapeWord::Kind(KindBits::from(3_u16)));
    assert_eq!(
        key.index().storage().scratch.len(),
        1_usize,
        "key scratch reflects pushed shape word"
    );
    key.mark_refused();
    assert_eq!(
        key.growth(),
        KeyGrowth::Refused,
        "mark_refused transitions growth to Refused"
    );
}
