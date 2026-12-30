//! Public crate factory constructing the top-level language connection service.

use crate::connection::interface::ConnectionServicePort;
use instrumentation::Instruments;

/// Construct the canonical language connection service bound to `instruments`.
#[must_use = "use the constructed connection service to validate provider sources"]
pub fn new(instruments: impl Instruments) -> impl ConnectionServicePort + Clone {
    crate::connection::factory::new(instruments)
}
