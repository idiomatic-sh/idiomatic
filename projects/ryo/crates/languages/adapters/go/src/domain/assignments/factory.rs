//! Bind the worker's assignments reader once.
use super::interface::AssignmentsServicePort;
use super::service::AssignmentsService;
use crate::domain::scope_lookup::interface::ScopeLookupServicePort;
use crate::domain::string_token::interface::StringTokenServicePort;
use ryo_language::Instruments;

/// Build the reader with the caller's instruments and syntax services.
pub(crate) fn new(
    instruments: impl Instruments,
    tokens: impl StringTokenServicePort + Send + Sync + 'static,
    scopes: impl ScopeLookupServicePort + Send + Sync + 'static,
) -> impl AssignmentsServicePort + Send + Sync + 'static {
    AssignmentsService::new(instruments, tokens, scopes)
}
