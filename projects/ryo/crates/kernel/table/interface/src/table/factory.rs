//! Bind caller-selected instrumentation into `TableService`.

use super::interface::TableServicePort;
use super::service::TableService;
use instrumentation::Instruments;

/// Construct the table primitives service.
pub(crate) fn new(instruments: impl Instruments) -> impl TableServicePort {
    TableService::new(instruments)
}
