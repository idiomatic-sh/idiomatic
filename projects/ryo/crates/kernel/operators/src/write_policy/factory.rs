//! Bind one recorder to all writes selected for this worker.
use super::interface::WritePolicyServicePort;
use super::service::WritePolicyService;
use instrumentation::Instruments;

/// The recorder follows the worker even when the provider borrows its table store.
pub fn new<I>(instruments: I) -> impl WritePolicyServicePort<Kit = I>
where
    I: Instruments,
{
    WritePolicyService::new(instruments)
}
