//! Select the CSS nodes implementation.
use super::interface::NodesServicePort;
use ryo_language::Instruments;

/// Bind the measuring kit for this worker.
pub(crate) fn new(instruments: impl Instruments) -> impl NodesServicePort + Clone {
    super::service::NodesService::new(instruments)
}
