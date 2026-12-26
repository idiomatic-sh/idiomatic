//! Shape key publication and clearing.
use super::interface::ShapesServicePort;
use super::types::{KeyGrowth, ShapeClass, ShapeClasses, ShapeIndex, ShapeKey};
use crate::author::concepts::keys;
use crate::author::concepts::keys::types::KeyAssignment;
use crate::author::concepts::keys::types::{RetainedKeyIndex, ShapeWord};
use instrumentation::Off;
use ryo_table::table::types::Position;
use ryo_tree::tree_read::types::KindBits;
use std::cell::OnceCell;
#[test]
fn clearing_removes_representatives_and_words() {
    check(&super::factory::new(Off, keys::factory::new(Off)));
}
fn check(service: &impl ShapesServicePort) {
    let mut index = ShapeIndex(OnceCell::from(RetainedKeyIndex::default()));
    let at = Position::from(0_u32);
    let held = index.0.get_mut().expect("initialized");
    held.classes.push(KeyAssignment::Assigned(at));
    let mut key = ShapeKey {
        index: held,
        growth: KeyGrowth::Whole,
    };
    service.push_shape_word(&mut key, ShapeWord::Kind(KindBits::from(1_u16)));
    assert_eq!(key.index.scratch.len(), 1);
    assert_eq!(service.child_class(&key, at), ShapeClass::Class(at));
    service.clear_shapes(&mut index);
    assert!(index.0.get().is_none());
    let empty = RetainedKeyIndex::default();
    assert_eq!(
        service.shape_class_at(&ShapeClasses(&empty), at),
        ShapeClass::Unclassed
    );
}
