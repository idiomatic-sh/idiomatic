//! Bind the caller's measurement kit behind [`PackWireServicePort`].

use super::interface::PackWireServicePort;
use super::service::PackWireService;
use instrumentation::Instruments;

/// Construct a compact binary wire reader/writer bound to `instruments`.
#[must_use = "use the constructed wire service as a PackWireServicePort"]
pub(crate) fn new<I>(instruments: I) -> impl PackWireServicePort<Instruments = I> + Clone
where
    I: Instruments,
{
    PackWireService::new(instruments)
}
