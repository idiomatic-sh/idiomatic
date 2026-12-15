//! Construct the component behind its contract.
use super::interface::PushdownServicePort;
use crate::partition::concepts::locality::interface::LocalityServicePort;
use instrumentation::Instruments;

/// Bind the supplied recorder and direct collaborators.
pub(crate) fn new(
    instruments: impl Instruments,
    locality: impl LocalityServicePort,
) -> impl PushdownServicePort {
    super::service::PushdownService::new(instruments, locality)
}
