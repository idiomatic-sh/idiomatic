//! Enumerate matching slots of one borrowed UTF-8 path.
use super::interface::CaptureWalkServicePort;
use super::service::CaptureWalkService;
use instrumentation::Instruments;

/// Bind the worker selection for all subsequent loans.
pub fn new<I>(instruments: I) -> impl CaptureWalkServicePort<Kit = I> + Clone + Send + Sync
where
    I: Instruments,
{
    CaptureWalkService::new(instruments)
}
