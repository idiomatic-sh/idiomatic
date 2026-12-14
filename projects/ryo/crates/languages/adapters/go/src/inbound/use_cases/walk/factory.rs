//! Bind the worker to the ports selected at the provider edge.

use crate::domain::file_view::types::GoWalk;
use ryo_language::walk::interface::WalkProviderServicePort;

/// Keep the selected ports for the lifetime of this worker.
pub(crate) fn new<I, P>(ports: P) -> impl WalkProviderServicePort<Instruments = I>
where
    I: ryo_language::Instruments,
    GoWalk<P>: WalkProviderServicePort<Instruments = I>,
{
    GoWalk { ports }
}
