//! Construct the component behind its contract.
use crate::partition::concepts::columns::interface::ColumnsServicePort;

use super::interface::SubtreeServicePort;
use super::service::SubtreeService;
use instrumentation::Instruments;

/// Bind the supplied recorder and direct collaborators.
pub fn new(
    columns: impl ColumnsServicePort,
    instruments: impl Instruments,
) -> impl SubtreeServicePort {
    SubtreeService::new(columns, instruments)
}
