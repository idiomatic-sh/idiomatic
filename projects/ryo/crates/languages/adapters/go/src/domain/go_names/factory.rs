//! Bind the worker's Go name reader once.

use super::interface::WriteNames;
use crate::domain::go_names::interface::GoNames;
use crate::domain::literals::interface::DecodeStrings;
use crate::domain::string_token::interface::StringTokenServicePort;

/// Build the reader with the caller's instruments and syntax services.
pub(crate) fn new(
    instruments: impl ryo_language::Instruments,
    names: impl GoNames + Send + Sync + 'static,
    tokens: impl StringTokenServicePort + Send + Sync + 'static,
    decoder: impl DecodeStrings + Send + Sync + 'static,
    scopes: impl crate::domain::scope_lookup::interface::ScopeLookupServicePort + Send + Sync + 'static,
) -> impl WriteNames + Send + Sync + 'static {
    super::service::NameWriter::new(instruments, names, tokens, decoder, scopes)
}
