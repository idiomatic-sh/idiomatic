//! Construct the component behind its contract.
use crate::partition::concepts::subtree::interface::SubtreeServicePort;

use crate::partition::concepts::columns::interface::ColumnsServicePort;

use crate::partition::concepts::anchors::interface::AnchorsServicePort;

use super::interface::ClassifyServicePort;
use super::service::ClassifyService;
use instrumentation::Instruments;

/// Bind the supplied recorder and direct collaborators.
pub fn new(
    anchors: impl AnchorsServicePort,
    columns: impl ColumnsServicePort,
    subtree: impl SubtreeServicePort,
    instruments: impl Instruments,
) -> impl ClassifyServicePort {
    ClassifyService::new(anchors, columns, subtree, instruments)
}
