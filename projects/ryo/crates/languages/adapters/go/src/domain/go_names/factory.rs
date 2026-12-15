//! Bind the worker's Go name reader once.

use super::interface::GoNamesServicePort;
use crate::domain::literals::interface::DecodeStrings;
use crate::domain::string_token::interface::StringTokenServicePort;

/// Build the reader with the caller's instruments and syntax services.
pub(crate) fn new(
    instruments: impl ryo_language::Instruments,
    dictionaries: impl ryo_language::Dictionaries,
    terms: impl ryo_language::Terms + Clone + Send + Sync + 'static,
    tokens: impl StringTokenServicePort + Clone + Send + Sync + 'static,
    decoder: impl DecodeStrings + Clone + Send + Sync + 'static,
    scopes: impl crate::domain::scope_lookup::interface::ScopeLookupServicePort
    + Clone
    + Send
    + Sync
    + 'static,
) -> impl GoNamesServicePort + Clone + Send + Sync + 'static {
    super::service::GoNamesService::new(instruments, dictionaries, terms, tokens, decoder, scopes)
}
