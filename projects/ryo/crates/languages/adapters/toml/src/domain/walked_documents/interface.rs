//! Contract for building the logical TOML document model from a walked file tree.
use crate::domain::file_view::types::{ModelledFile, TomlFile};
use ryo_language::Instruments;

/// Operations constructing the logical TOML document model from a walked syntax tree.
pub(crate) trait WalkedDocumentsServicePort<I: Instruments>:
    Clone + Send + Sync + 'static
{
    /// The model of the file, worked out on first use and cached for the rest of the file's fills.
    fn modelled<'a>(&self, file: &'a mut TomlFile<'_>) -> ModelledFile<'a>;
}
