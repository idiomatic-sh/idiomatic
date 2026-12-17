//! Bind language-specific source and symbol policies at the provider test edge.

use ryo_language::Instruments;
use ryo_language::author::concepts::symbol_table;
use symbol_table::interface::SymbolTableServicePort;

/// Share the selected kit between interning and spelling.
pub(crate) fn table(kit: impl Instruments) -> impl SymbolTableServicePort + Clone + Send + Sync {
    symbol_table::factory::new(ryo_provider_fixtures::terms(kit.clone()), kit)
}
