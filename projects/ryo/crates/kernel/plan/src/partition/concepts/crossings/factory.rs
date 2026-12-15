//! Construct the component behind its contract.
use super::interface::CrossingsServicePort;
use super::service::CrossingsService;
use crate::partition::concepts::columns::interface::ColumnsServicePort;
use crate::partition::concepts::demand::interface::DemandServicePort;
use crate::partition::concepts::filters::interface::FiltersServicePort;
use instrumentation::Instruments;

/// Bind the supplied recorder and direct collaborators.
pub(crate) fn new(
    instruments: impl Instruments,
    demand: impl DemandServicePort,
    subjects: impl ColumnsServicePort,
    filters: impl FiltersServicePort,
) -> impl CrossingsServicePort {
    CrossingsService::new(instruments, demand, subjects, filters)
}
