//! Implementation of `Model`: clears retained per-file read indexes and releases oversized buffers.

use super::interface::Model;
use super::types::{ReadIndexes, ShapeTable};
use ryo_language::{Keys as _, KeysService, Offset, RetainedKeyIndex};

/// Soft capacity retained in `ReadIndexes::line_starts` between files.
const SOFT_CAP_LINE_STARTS: usize = 8_192;

/// Soft capacity retained in `ShapeTable::classes` between files (matching `SOFT_CAP_TOKEN_BITS`).
const SOFT_CAP_SHAPE_CLASSES: usize = 65_536;

/// Stateless service implementing `Model`.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct ModelService;

impl Model for ModelService {
    fn clear(&self, indexes: &mut ReadIndexes) {
        self.release_shapes(&mut indexes.shapes);
        self.release_line_starts(&mut indexes.line_starts);
    }

    fn release_shapes(&self, shapes: &mut ShapeTable) {
        let oversized = shapes.classes.capacity() > SOFT_CAP_SHAPE_CLASSES;
        shapes.classes.clear();
        if oversized {
            shapes.classes.shrink_to(SOFT_CAP_SHAPE_CLASSES);
            shapes.index = RetainedKeyIndex::default();
        } else {
            KeysService.clear_keys(&mut shapes.index);
        }
    }

    fn release_line_starts(&self, line_starts: &mut Vec<Offset>) {
        line_starts.clear();
        if line_starts.capacity() > SOFT_CAP_LINE_STARTS {
            line_starts.shrink_to(SOFT_CAP_LINE_STARTS);
        }
    }
}
