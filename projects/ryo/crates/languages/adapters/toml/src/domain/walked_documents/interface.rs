//! Contract for building the logical TOML document model from a walked file tree.

use crate::domain::file_view::types::{ModelledFile, TomlFile, TomlSyntax};
use crate::domain::model::types::TomlModel;

/// Operations constructing the logical TOML document model from a walked syntax tree.
pub(crate) trait WalkedDocuments {
    /// The model of the file, worked out on first use and cached for the rest of the file's fills.
    fn modelled<'a, K>(&self, file: &'a mut TomlFile<'_, K>) -> ModelledFile<'a, K>
    where
        K: ryo_language::Instruments;
}

/// Resolve the file model once when the first dependent relation requests it.
pub(crate) trait BuildDocument {
    /// Refills `model` with the model of the file of `tree`, worked out in one pass over its top-level elements.
    fn build(&self, tree: &TomlSyntax<'_, impl ryo_language::Instruments>, model: &mut TomlModel);
}
