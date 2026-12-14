//! Bind the worker to the ports selected at the provider edge.

use crate::domain::file_view::types::RustWalk;
use ryo_language::walk::interface::WalkProviderServicePort;

/// Keep the selected ports for the lifetime of this worker.
pub(crate) fn new<I, P>(
    ports: P,
) -> impl WalkProviderServicePort<Instruments = I, Scratch = super::use_case::RustScratch>
where
    I: ryo_language::Instruments,
    RustWalk<P>: WalkProviderServicePort<Instruments = I, Scratch = super::use_case::RustScratch>,
{
    RustWalk { ports }
}
