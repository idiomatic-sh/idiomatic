//! Bind the probe pass to its caller-selected dependencies.
use super::interface::ProbeServicePort;

use super::service::ProbeService;
use instrumentation::Instruments;

/// Construct the configured probe pass.
pub fn new<I>(instruments: I) -> impl ProbeServicePort<Recorder = I>
where
    I: Instruments,
{
    ProbeService::new(instruments)
}
