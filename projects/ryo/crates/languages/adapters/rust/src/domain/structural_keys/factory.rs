//! Bind Rust structural key readers.
use super::interface::StructuralKeysServicePort;
use super::service::StructuralKeysService;
use crate::domain::rust_columns::interface::RustColumnsServicePort;
use ryo_language::Instruments;
use ryo_language::author::concepts::keys::interface::KeysServicePort;
use ryo_language::author::concepts::symbol_table::interface::SymbolTableServicePort;

/// Bind column reads and local structural equality policies.
pub(crate) fn new(
    instruments: impl Instruments,
    elements: impl RustColumnsServicePort + Send + Sync,
    words: impl SymbolTableServicePort + Send + Sync,
    keys: impl KeysServicePort + Send + Sync,
) -> impl StructuralKeysServicePort + Send + Sync {
    StructuralKeysService::new(elements, words, keys, instruments)
}
