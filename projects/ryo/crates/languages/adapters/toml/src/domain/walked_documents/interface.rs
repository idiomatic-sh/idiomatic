//! Contract for building the logical TOML document model from a walked file tree.

use crate::domain::file_view::types::{ModelledFile, TomlFile, TomlSyntax};
use crate::domain::key_slots::types::KeyText;
use crate::domain::model::types::TomlModel;
use ryo_language::Position;

/// Operations constructing the logical TOML document model from a walked syntax tree.
pub(crate) trait WalkedDocuments {
    /// The model of the file, worked out on first use and cached for the rest of the file's fills.
    fn modelled<'a, V, K>(&self, file: &'a mut TomlFile<'_, V, K>) -> ModelledFile<'a, K>
    where
        K: ryo_language::Instruments,
        V: BuildDocument;

    /// The text of the key the part at `at` says: a bare key is itself, a quoted one is what the library decoded.
    fn key_text<'a>(
        &self,
        tree: &TomlSyntax<'a, impl ryo_language::Instruments>,
        at: Position,
    ) -> KeyText<'a>;
}

/// Resolve the file model once when the first dependent relation requests it.
pub(crate) trait BuildDocument {
    /// Refills `model` with the model of the file of `tree`, worked out in one pass over its top-level elements.
    fn build(&self, tree: &TomlSyntax<'_, impl ryo_language::Instruments>, model: &mut TomlModel);
}
