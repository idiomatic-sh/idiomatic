//! Construct the profiled internal `LowerServicePort` implementation.

use super::interface::LowerServicePort;
use super::service::LowerService;
use instrumentation::Instruments;

/// Construct a profiled `LowerServicePort` with caller-supplied `instruments`.
#[must_use = "inject LowerServicePort into select::factory::new"]
pub fn new<I: Instruments>(instruments: I) -> impl LowerServicePort {
    LowerService::new(instruments)
}
