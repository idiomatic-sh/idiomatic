//! Implementation of `Model`: clears reusable per-file indexes while preserving capacity.

use super::interface::Model;
use super::types::{IndexState, ReadIndexes};
use ryo_language::{Keys as _, KeysService};

/// Stateless service implementing `Model`.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct ModelService;

impl Model for ModelService {
    fn clear(&self, indexes: &mut ReadIndexes) {
        let bindings = indexes.bindings.get_mut();
        bindings.names.clear();
        bindings.state = IndexState::Pending;
        let shapes = indexes.shapes.get_mut();
        KeysService.clear_keys(&mut shapes.index);
        shapes.classes.clear();
        indexes.lines.get_mut().clear();
        indexes.word_buf.get_mut().0.clear();
    }
}
