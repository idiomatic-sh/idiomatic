//! Bind the worker's specs reader.

use super::interface::SpecLookupServicePort;
use super::service::SpecLookupService;
use ryo_language::CellsServicePort;
use ryo_language::Instruments;
/// Use the worker recorder for syntax lookups.
pub(crate) fn new(
    instruments: impl Instruments,
    cells: impl CellsServicePort + Clone + Send + Sync + 'static,
) -> impl SpecLookupServicePort + Clone + Send + Sync + 'static {
    SpecLookupService::new(instruments, cells)
}
