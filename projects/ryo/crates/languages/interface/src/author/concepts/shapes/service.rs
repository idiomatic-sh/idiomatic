//! Operations on active shape keys and published classes.
use super::interface::ShapesServicePort;
use super::types::{KeyGrowth, ShapeClass, ShapeClasses, ShapeIndex, ShapeKey};
use crate::author::concepts::keys::interface::KeysServicePort;
use crate::author::concepts::keys::types::KeyAssignment;
use crate::author::concepts::keys::types::{KeyWordPush, ShapeWord};
use instrumentation::Instruments;
use instrumentation::PointName;
use ryo_table::table::types::Position;
/// Policy for reading and building expression classes.
#[derive(Clone)]
pub(super) struct ShapesService<I, K> {
    /// Caller's worker.
    instruments: I,
    /// Structural key policy.
    keys: K,
}
impl<I: Instruments, K: KeysServicePort> ShapesService<I, K> {
    /// Use the selected key operations on active shapes.
    pub(super) fn new(instruments: I, keys: K) -> Self {
        instruments.clone().measure_leaf(
            PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(ShapesService.new)
            )),
            || Self { instruments, keys },
        )
    }
}
impl<I: Instruments, K: KeysServicePort> ShapesServicePort for ShapesService<I, K> {
    fn child_class(&self, key: &ShapeKey<'_>, child: Position) -> ShapeClass {
        match usize::try_from(u32::from(child)).map_or(None, |at| key.index.classes.get(at)) {
            Some(KeyAssignment::Assigned(class)) => ShapeClass::Class(*class),
            Some(KeyAssignment::Unassigned) | None => ShapeClass::Unclassed,
        }
    }

    fn clear_shapes(&self, index: &mut ShapeIndex) {
        self.instruments.measure_leaf(
            concat!(
                module_path!(),
                stringify!(::),
                stringify!(ShapesService.clear_shapes)
            )
            .into(),
            || {
                if let Some(held) = index.0.take() {
                    self.keys.recycle_shape_keys(held);
                }
            },
        );
    }

    fn push_shape_word(&self, key: &mut ShapeKey<'_>, word: ShapeWord) {
        if self.keys.push_key_word(key.index, word) == KeyWordPush::IndexPartial {
            key.growth = KeyGrowth::Refused;
        }
    }

    fn shape_class_at(&self, classes: &ShapeClasses<'_>, at: Position) -> ShapeClass {
        match usize::try_from(u32::from(at)).map_or(None, |at| classes.0.classes.get(at)) {
            Some(KeyAssignment::Assigned(class)) => ShapeClass::Class(*class),
            Some(KeyAssignment::Unassigned) | None => ShapeClass::Unclassed,
        }
    }
}
