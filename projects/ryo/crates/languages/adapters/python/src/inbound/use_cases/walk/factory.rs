//! Bind the selected ports to the Python worker.

use super::use_case::WalkProviderService;
use ryo_language::walk::interface::WalkProviderServicePort;

/// Keep every selected dependency for the worker's lifetime.
pub(crate) fn new<I, P>(ports: P) -> impl WalkProviderServicePort<Instruments = I>
where
    I: ryo_language::Instruments,
    WalkProviderService<P>: WalkProviderServicePort<Instruments = I>,
{
    WalkProviderService::new(ports)
}
