//! Select the CSS nodes implementation.
use super::interface::NodesServicePort;
use super::service::NodesService;
use ryo_language::Instruments;

/// Bind the measuring kit for this worker.
pub(crate) fn new(instruments: impl Instruments) -> impl NodesServicePort + Clone {
    NodesService::new(instruments)
}
