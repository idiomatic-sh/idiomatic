//! Probe the selected native index and record its result.
use super::interface::NativeKeyedServicePort;
use super::service::NativeKeyedService;
use instrumentation::Instruments;

/// Retain the observer selected at worker construction.
pub fn new<I>(instruments: I) -> impl NativeKeyedServicePort + Clone + Send + Sync
where
    I: Instruments,
{
    NativeKeyedService::new(instruments)
}
