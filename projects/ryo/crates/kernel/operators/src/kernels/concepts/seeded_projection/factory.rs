//! Select the worker policy for a seeded projection.
use super::service::SeededProjectionService;
use crate::kernels::concepts::seeded_projection_binding::interface::SeededProjectionBindingServicePort;
use instrumentation::Instruments;

/// Supply the recorder before any file or table is borrowed.
pub fn new<I>(kit: I) -> impl SeededProjectionBindingServicePort<Kit = I>
where
    I: Instruments,
{
    SeededProjectionService::new(kit)
}
