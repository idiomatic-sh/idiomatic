//! Construct the component behind its contract.
use crate::partition::concepts::columns::interface::ColumnsServicePort;

use super::interface::OriginServicePort;
use super::service::OriginService;
use instrumentation::Instruments;

/// Bind the supplied recorder and direct collaborators.
pub fn new(
    columns: impl ColumnsServicePort,
    instruments: impl Instruments,
) -> impl OriginServicePort {
    OriginService::new(columns, instruments)
}
