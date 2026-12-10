//! Implementation of `Model`: clears retained per-file read indexes.

use super::interface::Model;
use super::types::ReadIndexes;
use ryo_language::{Shapes as _, ShapesService};

/// Stateless service implementing `Model`.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct ModelService;

impl Model for ModelService {
    fn clear(&self, indexes: &mut ReadIndexes) {
        ShapesService.clear_shapes(&mut indexes.shapes);
        indexes.line_starts.clear();
    }
}
