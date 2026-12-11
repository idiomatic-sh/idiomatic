//! Implementation of `Model`: clears reusable per-file indexes while shrinking oversized buffers.

use super::interface::Model;
use super::types::{IndexState, ReadIndexes};
use ryo_language::{Keys as _, KeysService, RetainedKeyIndex};

/// Soft capacity retained in `BindingIndex::names` and `ReadIndexes::lines` between files.
const SOFT_CAP_NAMES_AND_LINES: usize = 4_096;

/// Soft capacity retained in `ShapeTable::classes` between files (`16384 × 8 B = 128 KiB`).
const SOFT_CAP_SHAPE_CLASSES: usize = 16_384;

/// Soft byte capacity retained in `ReadIndexes::word_buf` between files (`4 KiB`).
const SOFT_CAP_WORD_BUF_BYTES: usize = 4_096;

/// Stateless service implementing `Model`.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct ModelService;

impl Model for ModelService {
    fn clear(&self, indexes: &mut ReadIndexes) {
        let bindings = indexes.bindings.get_mut();
        bindings.names.clear();
        if bindings.names.capacity() > SOFT_CAP_NAMES_AND_LINES {
            bindings.names.shrink_to(SOFT_CAP_NAMES_AND_LINES);
        }
        bindings.state = IndexState::Pending;
        let shapes = indexes.shapes.get_mut();
        let oversized_shapes = shapes.classes.capacity() > SOFT_CAP_SHAPE_CLASSES;
        shapes.classes.clear();
        if oversized_shapes {
            shapes.classes.shrink_to(SOFT_CAP_SHAPE_CLASSES);
            shapes.index = RetainedKeyIndex::default();
        } else {
            KeysService.clear_keys(&mut shapes.index);
        }
        let lines = indexes.lines.get_mut();
        lines.clear();
        if lines.capacity() > SOFT_CAP_NAMES_AND_LINES {
            lines.shrink_to(SOFT_CAP_NAMES_AND_LINES);
        }
        let word_buf = &mut indexes.word_buf.get_mut().0;
        word_buf.clear();
        if word_buf.capacity() > SOFT_CAP_WORD_BUF_BYTES {
            word_buf.shrink_to(SOFT_CAP_WORD_BUF_BYTES);
        }
    }
}
