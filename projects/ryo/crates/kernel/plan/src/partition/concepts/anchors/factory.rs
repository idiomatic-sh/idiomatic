//! Construct the component behind its contract.
use crate::partition::concepts::columns::interface::ColumnsServicePort;

use super::interface::AnchorsServicePort;
use super::service::AnchorsService;
use instrumentation::Instruments;

/// Bind the supplied recorder and direct collaborators.
pub fn new(
    columns: impl ColumnsServicePort,
    instruments: impl Instruments,
) -> impl AnchorsServicePort {
    AnchorsService::new(columns, instruments)
}
