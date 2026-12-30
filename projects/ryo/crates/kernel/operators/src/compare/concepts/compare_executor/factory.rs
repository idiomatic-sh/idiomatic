//! Factory for the measured `CompareExecutorServicePort`.

use super::interface::CompareExecutorServicePort;
use super::service::CompareExecutorService;
use instrumentation::Instruments;

/// Construct a measured `CompareExecutorServicePort` with caller-supplied instrumentation.
#[must_use = "use the constructed comparison executor rather than discarding it"]
pub fn new<I>(instruments: I) -> impl CompareExecutorServicePort
where
    I: Instruments,
{
    CompareExecutorService::new(instruments)
}
