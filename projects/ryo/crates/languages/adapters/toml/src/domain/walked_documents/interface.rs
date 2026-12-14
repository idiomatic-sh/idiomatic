//! Contract for building the logical TOML document model from a walked file tree.

use crate::domain::file_view::types::{ModelledFile, TomlFile, TomlSyntax};
use crate::domain::key_slots::types::KeyText;
use ryo_language::Position;

/// Operations constructing the logical TOML document model from a walked syntax tree.
pub(crate) trait WalkedDocumentsServicePort<I: ryo_language::Instruments>:
    Clone + Send + Sync + 'static
{
    /// The model of the file, worked out on first use and cached for the rest of the file's fills.
    fn modelled<'a>(&self, file: &'a mut TomlFile<'_, I>) -> ModelledFile<'a, I>;

    /// The text of the key the part at `at` says: a bare key is itself, a quoted one is what the library decoded.
    fn key_text<'a>(&self, tree: &TomlSyntax<'a, I>, at: Position) -> KeyText<'a>;
}
