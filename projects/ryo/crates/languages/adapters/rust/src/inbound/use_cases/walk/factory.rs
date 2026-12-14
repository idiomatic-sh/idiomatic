//! Bind the worker to the ports selected at the provider edge.

use super::use_case::{RustScratch, WalkProviderService};
use ryo_language::walk::interface::WalkProviderServicePort;

/// Keep the selected ports for the lifetime of this worker.
pub(crate) fn new<I, P>(
    ports: P,
) -> impl WalkProviderServicePort<Instruments = I, Scratch = RustScratch>
where
    I: ryo_language::Instruments,
    WalkProviderService<P>: WalkProviderServicePort<Instruments = I, Scratch = RustScratch>,
{
    WalkProviderService::new(ports)
}
