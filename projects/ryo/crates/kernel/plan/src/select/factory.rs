//! Construct the profiled `SelectServicePort` facade.

use super::concepts::lower::interface::LowerServicePort;
use super::interface::SelectServicePort;
use super::service::SelectService;
use instrumentation::Instruments;

/// Construct a profiled `SelectServicePort` delegating arena lowering to `lower`.
#[must_use = "call SelectServicePort methods to lower selector arenas into canonical plans"]
pub fn new<L, I>(lower: L, instruments: I) -> impl SelectServicePort
where
    L: LowerServicePort,
    I: Instruments,
{
    SelectService::new(lower, instruments)
}
