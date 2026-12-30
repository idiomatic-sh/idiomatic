//! Component factory constructing the top-level language connection service.

use super::interface::ConnectionServicePort;
use super::service::ConnectionService;
use instrumentation::Instruments;

/// Construct the connection service bound to `instruments`.
#[must_use = "use the constructed connection service to validate provider sources"]
pub(crate) fn new(instruments: impl Instruments) -> impl ConnectionServicePort + Clone {
    ConnectionService::new(instruments)
}
