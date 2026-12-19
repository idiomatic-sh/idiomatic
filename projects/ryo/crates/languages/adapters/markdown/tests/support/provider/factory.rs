//! Bind provider-specific policies to the shared test and benchmark edge.
use ryo_language::Instruments;
use ryo_language::author::concepts::{builders, element_reads, source_trees, symbol_table};

use source_trees::interface::SourceTreesServicePort;
use symbol_table::interface::SymbolTableServicePort;

/// Share the supplied kit between interning and spelling.
pub(crate) fn table(kit: impl Instruments) -> impl SymbolTableServicePort + Clone + Send + Sync {
    symbol_table::factory::new(ryo_provider_fixtures::terms(kit.clone()), kit)
}

/// Markdown produces its own token stream. The adapter uses the source policy for text access.
pub(crate) fn source(kit: impl Instruments) -> impl SourceTreesServicePort + Send + Sync {
    let builders = builders::factory::new(
        kit.clone(),
        element_reads::factory::new(kit.clone()),
        table(kit.clone()),
    );
    source_trees::factory::new(kit, builders, |_, _, _| {})
}
