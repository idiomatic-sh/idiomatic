//! Bind the selected ports to the Python worker.

use crate::domain::model_view::types::ProviderWalk;
use ryo_language::walk::interface::WalkProviderServicePort;

/// Keep every selected dependency for the worker's lifetime.
pub(crate) fn new<I, P>(ports: P) -> impl WalkProviderServicePort<Instruments = I>
where
    I: ryo_language::Instruments,
    ProviderWalk<P>: WalkProviderServicePort<Instruments = I>,
{
    ProviderWalk { ports }
}
