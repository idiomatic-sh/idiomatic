//! Implementation of `Model`: clearing reusable document model tables between files.

use super::interface::Model;
use super::types::TomlModel;

/// Stateless service implementing `Model`.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct ModelService;

impl Model for ModelService {
    fn clear(&self, model: &mut TomlModel) {
        model.mappings.clear();
        model.entries.clear();
        model.elements.clear();
        model.children.clear();
        model.counts.clear();
    }
}
