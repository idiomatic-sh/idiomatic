//! Select the index reader for one worker.
use super::interface::ModelServicePort;
use super::service::ModelService;
use ryo_language::Instruments;
use ryo_language::author::concepts::keys::interface::KeysServicePort as Keys;
use ryo_language::author::concepts::symbol_table::interface::SymbolTableServicePort;
/// Share the reset operation with the line reader.
pub(crate) fn new(
    instruments: impl Instruments,
    words: impl SymbolTableServicePort + Clone + Send + Sync + 'static,
    keys: impl Keys + Clone + Send + Sync + 'static,
) -> impl ModelServicePort + Clone + Send + Sync + 'static {
    ModelService::new(instruments, words, keys)
}
