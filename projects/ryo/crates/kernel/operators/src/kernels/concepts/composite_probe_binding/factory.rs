//! Select the worker composite-key probe binding and its recording scope.
use super::interface::CompositeProbeBindingServicePort;
use super::service::CompositeProbeBindingService;
use instrumentation::Instruments;

/// Retain one recorder across composite-key probe comparisons.
pub fn new<I>(instruments: I) -> impl CompositeProbeBindingServicePort + Clone + Send + Sync
where
    I: Instruments,
{
    CompositeProbeBindingService::new(instruments)
}
