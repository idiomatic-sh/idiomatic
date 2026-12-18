//! Compose the symbol table needed by the independent integration targets.
use instrumentation::Off;
use ryo_language::author::concepts::symbol_table;
use ryo_language::author::concepts::symbol_table::interface::SymbolTableServicePort;

/// Use the complete language vocabulary while recording no per-file samples.
pub(crate) fn table() -> impl SymbolTableServicePort + Clone + Send + Sync {
    symbol_table::factory::new(super::fixture_terms::new(Off), Off)
}
