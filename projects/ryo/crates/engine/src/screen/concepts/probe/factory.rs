//! Bind the probe pass to its caller-selected dependencies.
use super::interface::ProbeServicePort;
use super::service::ProbeService;
use instrumentation::Instruments;

/// Construct the configured probe pass.
pub(crate) fn new(instruments: impl Instruments) -> impl ProbeServicePort {
    ProbeService::new(instruments)
}
