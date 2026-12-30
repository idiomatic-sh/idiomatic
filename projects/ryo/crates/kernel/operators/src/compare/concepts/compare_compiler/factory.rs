//! Factory for the measured `CompareCompilerServicePort`.

use super::interface::CompareCompilerServicePort;
use super::service::CompareCompilerService;
use instrumentation::Instruments;
use ryo_plan::compare_plan::concepts::compare_lowerer::interface::CompareLowererServicePort;

/// Construct a measured `CompareCompilerServicePort` with caller-supplied compare lowerer and instrumentation.
#[must_use = "use the constructed comparison compiler rather than discarding it"]
pub fn new<L, I>(compare_lower: L, instruments: I) -> impl CompareCompilerServicePort
where
    L: CompareLowererServicePort,
    I: Instruments,
{
    CompareCompilerService::new(compare_lower, instruments)
}
