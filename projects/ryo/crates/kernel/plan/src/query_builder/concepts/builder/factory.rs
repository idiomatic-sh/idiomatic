//! Bind canonical pattern and compare lowerers into `BuilderService`.

use super::interface::BuilderServicePort;
use super::service::BuilderService;
use crate::compare_plan::concepts::compare_lowerer::interface::CompareLowererServicePort;
use crate::pattern_lower::interface::PatternLowerServicePort;
use instrumentation::Instruments;

/// Construct the internal builder core service.
#[must_use = "use the builder core to lower typed QuerySpec and MultiQuerySpec inputs"]
pub fn new(
    pattern_lower: impl PatternLowerServicePort,
    compare_lower: impl CompareLowererServicePort,
    instruments: impl Instruments,
) -> impl BuilderServicePort {
    BuilderService::new(pattern_lower, compare_lower, instruments)
}
