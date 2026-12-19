//! Select the module manifest reader.
use super::interface::ModfileServicePort;
use super::service::ModfileService;
use ryo_language::Instruments;
/// Bind the selected worker's recorder to the manifest grammar.
pub(crate) fn new(
    instruments: impl Instruments,
) -> impl ModfileServicePort + Send + Sync + 'static {
    ModfileService::new(instruments)
}
