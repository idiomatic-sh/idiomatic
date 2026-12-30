//! Construct the profiled top-level `PatternLowerServicePort` from an injected internal lowerer.

use super::interface::PatternLowerServicePort;
use super::service::PatternLowerService;
use crate::pattern_plan::concepts::pattern_lowerer::interface::PatternLowererServicePort;
use instrumentation::Instruments;

/// Construct a profiled `PatternLowerServicePort` wrapping `lowerer` and `instruments`.
#[must_use = "use the pattern lowerer to lower structural rules and extract clauses"]
pub fn new<L, I>(lowerer: L, instruments: I) -> impl PatternLowerServicePort
where
    L: PatternLowererServicePort,
    I: Instruments,
{
    PatternLowerService::new(lowerer, instruments)
}
