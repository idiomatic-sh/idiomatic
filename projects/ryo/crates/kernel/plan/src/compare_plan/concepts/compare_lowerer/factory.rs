//! Factory for the measured `CompareLowererServicePort`.

use super::interface::CompareLowererServicePort;
use super::service::CompareLowererService;
use instrumentation::Instruments;

/// Construct a measured `CompareLowererServicePort` backed by `instruments`.
#[must_use = "use the constructed compare lowerer rather than discarding it"]
pub fn new<I>(instruments: I) -> impl CompareLowererServicePort
where
    I: Instruments,
{
    CompareLowererService::new(instruments)
}
