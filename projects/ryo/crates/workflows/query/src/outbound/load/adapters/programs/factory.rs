//! Construct the programs adapter behind the load port.

use super::adapter::{GroupCacheServicePort, LoadProgramsAdapter};
use crate::outbound::load::interface::LoadOutboundPort;
use instrumentation::Instruments;
use ryo_programs::load::interface::LoadServicePort;

/// Bind the caller's inputs to the programs adapter.
#[must_use = "use the constructed load port"]
pub(crate) fn new<L, I, C>(loader: L, cache: C, instruments: I) -> impl LoadOutboundPort
where
    L: LoadServicePort,
    I: Instruments,
    C: GroupCacheServicePort<I>,
{
    LoadProgramsAdapter::new(loader, cache, instruments)
}
