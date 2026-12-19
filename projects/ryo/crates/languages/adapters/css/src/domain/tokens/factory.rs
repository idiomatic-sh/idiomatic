//! Select the CSS tokens implementation.
use super::interface::TokensServicePort;
use super::service::TokensService;
use ryo_language::Instruments;

/// Bind the measuring kit for this worker.
pub(crate) fn new(instruments: impl Instruments) -> impl TokensServicePort + Clone {
    TokensService::new(instruments)
}
