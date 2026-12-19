//! Open a hierarchy worker for the lifetime of the selected readers.
use super::service::AxisService;
use crate::kernels::concepts::axis_binding::interface::AxisBindingServicePort;
use instrumentation::Instruments;

/// Select the hierarchy implementation and recorder before opening a file.
pub fn new<I>(kit: I) -> impl AxisBindingServicePort<Kit = I> + Clone + Send + Sync
where
    I: Instruments,
{
    AxisService::new(kit)
}
