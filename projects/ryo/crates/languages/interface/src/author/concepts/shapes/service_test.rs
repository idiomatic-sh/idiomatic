//! Shape key publication and clearing.
use super::interface::ShapesServicePort;
use super::types::{KeyGrowth, ShapeClass, ShapeClasses, ShapeIndex, ShapeKey};
use crate::author::concepts::keys;
use crate::author::concepts::keys::types::ShapeWord;
use instrumentation::Off;
use ryo_table::table::types::Position;
use ryo_tree::tree_read::types::KindBits;
#[test]
fn clearing_removes_representatives_and_words() {
    check(&super::factory::new(Off, keys::factory::new(Off)));
}
fn check(service: &impl ShapesServicePort) {
    let mut index = ShapeIndex::default();
    let at = Position::from(0_u32);
    index.0.get_mut().classes.push(Some(at));
    let mut key = ShapeKey {
        index: index.0.get_mut(),
        growth: KeyGrowth::Whole,
    };
    service.push_shape_word(&mut key, ShapeWord::Kind(KindBits::from(1_u16)));
    assert_eq!(key.index.scratch.len(), 1);
    assert_eq!(service.child_class(&key, at), ShapeClass::Class(at));
    service.clear_shapes(&mut index);
    assert_eq!(index.0.get_mut().scratch.len(), 0);
    assert_eq!(
        service.shape_class_at(&ShapeClasses(index.0.borrow()), at),
        ShapeClass::Unclassed
    );
}
