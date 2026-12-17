//! Bind language-specific source and symbol policies at the provider test edge.

use ryo_language::Instruments;
use ryo_language::author::concepts::{builders, element_reads, source_trees, symbol_table};
use source_trees::interface::SourceTreesServicePort;
use symbol_table::interface::SymbolTableServicePort;

/// Share the selected kit between interning and spelling.
pub(crate) fn table(kit: impl Instruments) -> impl SymbolTableServicePort + Clone + Send + Sync {
    symbol_table::factory::new(ryo_provider_fixtures::terms(kit.clone()), kit)
}

/// Read the valid UTF-8 prefix. The JSON writer emits gaps directly from parser ranges.
pub(crate) fn source(kit: impl Instruments) -> impl SourceTreesServicePort + Send + Sync {
    let builders = builders::factory::new(
        kit.clone(),
        element_reads::factory::new(kit.clone()),
        table(kit.clone()),
    );
    source_trees::factory::new(kit, builders, |_, _, _| {})
}
