//! Component factory constructing the measured flat-tree validation service.

use super::interface::TreeServicePort;
use super::service::TreeService;
use instrumentation::Instruments;

/// Construct the flat-tree validation service bound to `instruments`.
#[must_use = "use the constructed tree service to validate flat preorder trees"]
pub fn new(instruments: impl Instruments) -> impl TreeServicePort + Clone {
    TreeService::new(instruments)
}
