//! Component factory constructing the measured draft-arena service.

use super::interface::DraftServicePort;
use super::service::DraftService;
use crate::tree::interface::TreeServicePort;
use instrumentation::Instruments;

/// Construct the draft-arena service bound to `instruments` and `tree`.
#[must_use = "use the constructed draft service to propagate spans and flatten draft arenas"]
pub fn new(
    instruments: impl Instruments,
    tree: impl TreeServicePort + Clone,
) -> impl DraftServicePort + Clone {
    DraftService::new(instruments, tree)
}
