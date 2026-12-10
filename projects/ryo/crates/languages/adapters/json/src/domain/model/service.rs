//! Stateless service implementing `Model` buffer resets.

use super::interface::Model;
use super::types::JsonModel;

/// Stateless service resetting `JsonModel` between files without releasing heap capacity.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct ModelService;

impl Model for ModelService {
    fn clear(&self, model: &mut JsonModel) {
        model.places.clear();
        model.line_starts.clear();
    }
}
