//! Construct the worker's token scanner and vocabulary.
use super::interface::TokenLinksServicePort;
use super::service::TokenLinksService;
use ryo_language::Instruments;

/// Bind the recorder before the worker reads its first file.
pub(crate) fn new(
    instruments: impl Instruments,
) -> impl TokenLinksServicePort + Clone + Send + Sync + 'static {
    TokenLinksService::new(instruments)
}
