//! Bind caller-selected instrumentation into `TableService`.

use super::interface::TableServicePort;
use super::service::TableService;
use instrumentation::Instruments;

/// Construct the table primitives service.
#[must_use = "use the table primitives service to construct measured spans"]
pub fn new(instruments: impl Instruments) -> impl TableServicePort {
    TableService::new(instruments)
}
