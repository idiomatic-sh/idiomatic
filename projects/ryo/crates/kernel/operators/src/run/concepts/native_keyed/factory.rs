//! Probe the selected native index and record its result.
use super::interface::NativeKeyedServicePort;
use super::service::NativeKeyedService;
use instrumentation::Instruments;

/// Borrow the observer already installed for this kernel execution.
pub(crate) fn new<I>(instruments: &I) -> impl NativeKeyedServicePort + '_
where
    I: Instruments,
{
    NativeKeyedService::new(instruments)
}
