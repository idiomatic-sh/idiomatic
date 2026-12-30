//! Factory for the measured `CompareLowererServicePort`.

use super::interface::CompareLowererServicePort;
use super::service::CompareLowererService;
use crate::pattern_lower::interface::PatternLowerServicePort;
use instrumentation::Instruments;

/// Construct a measured `CompareLowererServicePort` backed by `pattern_lowerer` and `instruments`.
#[must_use = "use the constructed compare lowerer rather than discarding it"]
pub fn new<PL, I>(pattern_lowerer: PL, instruments: I) -> impl CompareLowererServicePort
where
    PL: PatternLowerServicePort,
    I: Instruments,
{
    CompareLowererService::new(pattern_lowerer, instruments)
}
