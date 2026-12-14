//! Bind the worker's assignments reader once.

use super::interface::WriteStatements;
use crate::domain::string_token::interface::StringTokenServicePort;

/// Build the reader with the caller's instruments and syntax services.
pub(crate) fn new(
    instruments: impl ryo_language::Instruments,
    tokens: impl StringTokenServicePort + Send + Sync + 'static,
    scopes: impl crate::domain::scope_lookup::interface::ScopeLookupServicePort + Send + Sync + 'static,
) -> impl WriteStatements + Send + Sync + 'static {
    super::service::StatementWriter::new(instruments, tokens, scopes)
}
