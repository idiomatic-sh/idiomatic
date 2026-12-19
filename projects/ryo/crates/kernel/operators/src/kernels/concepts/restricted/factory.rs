//! Select the worker policy for a bounded probe.
use super::service::RestrictedService;
use crate::kernels::concepts::restricted_binding::interface::RestrictedBindingServicePort;
use instrumentation::Instruments;

/// Supply the recorder before any file or table is borrowed.
pub fn new<I>(kit: I) -> impl RestrictedBindingServicePort<Kit = I>
where
    I: Instruments,
{
    RestrictedService::new(kit)
}
