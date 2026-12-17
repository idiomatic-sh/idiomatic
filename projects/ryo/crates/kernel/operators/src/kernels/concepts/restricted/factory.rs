//! Select the worker policy for a bounded probe.
use super::service::RestrictedService;
use crate::kernels::concepts::restricted_binding::interface::RestrictedBindingServicePort;
use instrumentation::Instruments;

/// Supply the recorder before any file or table is borrowed.
pub fn new<I: Instruments>(kit: I) -> impl RestrictedBindingServicePort<Kit = I> {
    RestrictedService::new(kit)
}
