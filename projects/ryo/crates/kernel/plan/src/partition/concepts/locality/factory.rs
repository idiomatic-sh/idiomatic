//! Construct the component behind its contract.
use super::interface::LocalityServicePort;
use crate::partition::concepts::classify::interface::ClassifyServicePort;
use crate::partition::concepts::subtree::interface::SubtreeServicePort;
use instrumentation::Instruments;

/// Bind the supplied recorder and direct collaborators.
pub(crate) fn new(
    instruments: impl Instruments,
    classes: impl SubtreeServicePort,
    classifier: impl ClassifyServicePort,
) -> impl LocalityServicePort {
    super::service::LocalityService::new(instruments, classes, classifier)
}
