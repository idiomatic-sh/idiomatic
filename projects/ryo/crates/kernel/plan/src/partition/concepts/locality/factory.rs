//! Construct the component behind its contract.
use crate::partition::concepts::columns::interface::ColumnsServicePort;

use crate::partition::concepts::anchors::interface::AnchorsServicePort;

use super::interface::LocalityServicePort;
use super::service::LocalityService;
use crate::partition::concepts::classify::interface::ClassifyServicePort;
use crate::partition::concepts::subtree::interface::SubtreeServicePort;
use instrumentation::Instruments;

/// Bind the supplied recorder and direct collaborators.
pub fn new(
    anchors: impl AnchorsServicePort,
    columns: impl ColumnsServicePort,
    instruments: impl Instruments,
    classes: impl SubtreeServicePort,
    classifier: impl ClassifyServicePort,
) -> impl LocalityServicePort {
    LocalityService::new(anchors, columns, instruments, classes, classifier)
}
