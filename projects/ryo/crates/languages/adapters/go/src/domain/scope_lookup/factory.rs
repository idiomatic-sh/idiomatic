//! Bind the worker's scopes reader.

use super::interface::ScopeLookupServicePort;
use super::service::ScopeLookupService;
use ryo_language::CellsServicePort;
use ryo_language::Instruments;
/// Use the worker recorder for syntax lookups.
pub(crate) fn new(
    instruments: impl Instruments,
    cells: impl CellsServicePort + Clone + Send + Sync + 'static,
) -> impl ScopeLookupServicePort + Clone + Send + Sync + 'static {
    ScopeLookupService::new(instruments, cells)
}
