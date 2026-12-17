//! Stop at the first requested relation supported by the language.
use crate::author::concepts::symbol_table::types::Symbols;
use crate::connection::concepts::declared::types::WantedMatch;
use crate::connection::types::Coverage;
use instrumentation::Instruments;
use ryo_relations::terms::types::Symbol;
use ryo_table::table::types::NameText;

/// The project worker shared by manifest selection and all registered readers.
pub trait ManifestServicePort: Send + Sync {
    /// Recorder used to measure the linked project.
    type Kit: Instruments;
    /// Borrow the recorder for provider-specific measurements.
    fn instruments(&self) -> &Self::Kit;
    /// Intern a derived project spelling without borrowing source file bytes.
    fn intern(&self, symbols: &mut Symbols, name: NameText<'_>) -> Symbol;

    /// Stop at the first requested relation supported by the language.
    fn select(&self, requested: impl Iterator<Item = Coverage>) -> WantedMatch;
}
