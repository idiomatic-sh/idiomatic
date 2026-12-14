//! Bind the scope rows projection.
use crate::domain::scope_lookup::interface::ScopeLookupServicePort;

use super::interface::ScopesServicePort;
/// Bind syntax lookup and worker measurement together.
pub(crate) fn new(
    instruments: impl ryo_language::Instruments,
    reader: impl ScopeLookupServicePort + Send + Sync + 'static,
) -> impl ScopesServicePort + Send + Sync + 'static {
    super::service::ScopesService::new(instruments, reader)
}
