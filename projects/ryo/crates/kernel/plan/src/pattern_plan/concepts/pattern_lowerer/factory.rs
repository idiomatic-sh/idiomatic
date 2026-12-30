//! Factory for the measured `PatternLowererServicePort`.

use super::interface::PatternLowererServicePort;
use super::service::PatternLowererService;
use instrumentation::Instruments;

/// Construct a measured `PatternLowererServicePort` with caller-supplied instrumentation.
#[must_use = "use the constructed pattern lowerer rather than discarding it"]
pub fn new<I>(instruments: I) -> impl PatternLowererServicePort
where
    I: Instruments,
{
    PatternLowererService::new(instruments)
}
