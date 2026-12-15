//! Bind the worker's Go name reader once.

use super::interface::GoNamesServicePort;
use crate::domain::literals::interface::LiteralsServicePort;
use crate::domain::string_token::interface::StringTokenServicePort;

/// Build the reader with the caller's instruments and syntax services.
pub(crate) fn new<I>(
    instruments: I,
    dictionaries: impl ryo_language::Dictionaries<Instruments = I>,
    terms: impl ryo_language::Terms + Clone + Send + Sync + 'static,
    tokens: impl StringTokenServicePort + Clone + Send + Sync + 'static,
    decoder: impl LiteralsServicePort + Clone + Send + Sync + 'static,
    scopes: impl crate::domain::scope_lookup::interface::ScopeLookupServicePort
    + Clone
    + Send
    + Sync
    + 'static,
) -> impl GoNamesServicePort + Clone + Send + Sync + 'static
where
    I: ryo_language::Instruments,
{
    super::service::GoNamesService::new(instruments, dictionaries, terms, tokens, decoder, scopes)
}
