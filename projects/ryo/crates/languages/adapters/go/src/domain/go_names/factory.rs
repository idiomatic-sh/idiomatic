//! Bind the worker's Go name reader once.
use super::interface::GoNamesServicePort;
use super::service::GoNamesService;
use crate::domain::literals::interface::LiteralsServicePort;
use crate::domain::scope_lookup::interface::ScopeLookupServicePort;
use crate::domain::string_token::interface::StringTokenServicePort;
use ryo_language::{Dictionaries, Instruments, Terms};

/// Build the reader with the caller's instruments and syntax services.
pub(crate) fn new<I>(
    instruments: I,
    dictionaries: impl Dictionaries<Instruments = I>,
    terms: impl Terms + Clone + Send + Sync + 'static,
    tokens: impl StringTokenServicePort + Clone + Send + Sync + 'static,
    decoder: impl LiteralsServicePort + Clone + Send + Sync + 'static,
    scopes: impl ScopeLookupServicePort + Clone + Send + Sync + 'static,
) -> impl GoNamesServicePort + Clone + Send + Sync + 'static
where
    I: Instruments,
{
    GoNamesService::new(instruments, dictionaries, terms, tokens, decoder, scopes)
}
