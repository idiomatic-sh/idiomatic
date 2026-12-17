//! Bind the scope rows projection.

use super::interface::ScopesServicePort;
use super::service::ScopesService;
use crate::domain::scope_lookup::interface::ScopeLookupServicePort;
use ryo_language::Instruments;
/// Bind syntax lookup and worker measurement together.
pub(crate) fn new(
    instruments: impl Instruments,
    reader: impl ScopeLookupServicePort + Send + Sync + 'static,
) -> impl ScopesServicePort + Send + Sync + 'static {
    ScopesService::new(instruments, reader)
}
