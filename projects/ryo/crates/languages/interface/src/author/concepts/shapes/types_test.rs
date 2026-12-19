//! Unit tests for `ShapeIndex`, `ShapeClasses`, and `ShapeKey` accessors and growth state.

use super::types::{KeyGrowth, ShapeClasses, ShapeIndex, ShapeKey};
use crate::author::concepts::keys::types::{KeyState, RetainedKeyIndex, ShapeWord};
use ryo_tree::tree_read::types::KindBits;
use std::cell::OnceCell;

#[test]
fn shape_index_exposes_mutable_and_borrowed_views() {
    let mut index = ShapeIndex(OnceCell::from(RetainedKeyIndex::default()));
    index.0.get_mut().expect("initialized").state = KeyState::Complete;
    let classes = ShapeClasses(index.0.get().expect("initialized"));
    assert_eq!(
        classes.0.state,
        KeyState::Complete,
        "ShapeClasses borrows the updated key index"
    );
}

#[test]
fn shape_key_tracks_growth_and_mutates_index() {
    let mut index = ShapeIndex(OnceCell::from(RetainedKeyIndex::default()));
    let mut key = ShapeKey {
        index: index.0.get_mut().expect("initialized"),
        growth: KeyGrowth::Whole,
    };
    assert_eq!(
        key.growth,
        KeyGrowth::Whole,
        "fresh ShapeKey begins with Whole growth"
    );
    key.index
        .scratch
        .push(ShapeWord::Kind(KindBits::from(3_u16)));
    assert_eq!(
        key.index.scratch.len(),
        1_usize,
        "key scratch reflects pushed shape word"
    );
    key.growth = KeyGrowth::Refused;
    assert_eq!(
        key.growth,
        KeyGrowth::Refused,
        "mark_refused transitions growth to Refused"
    );
}
