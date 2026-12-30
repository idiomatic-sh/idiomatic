//! Bind caller-selected instrumentation into the table primitives service.

use crate::table::interface::TableServicePort;
use instrumentation::Instruments;

/// Construct the table primitives service from caller-selected instrumentation.
#[must_use = "use the table primitives service to construct measured spans"]
pub fn new(instruments: impl Instruments) -> impl TableServicePort {
    crate::table::factory::new(instruments)
}
