//! Construct the component behind its contract.
use crate::partition::concepts::columns::interface::ColumnsServicePort;

use super::interface::FiltersServicePort;
use super::service::FiltersService;
use instrumentation::Instruments;

/// Bind the supplied recorder and direct collaborators.
pub fn new(
    columns: impl ColumnsServicePort,
    instruments: impl Instruments,
) -> impl FiltersServicePort {
    FiltersService::new(columns, instruments)
}
