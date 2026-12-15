//! Construct the component behind its contract.
use super::interface::FiltersServicePort;
use super::service::FiltersService;
use instrumentation::Instruments;

/// Bind the supplied recorder and direct collaborators.
pub(crate) fn new(instruments: impl Instruments) -> impl FiltersServicePort {
    FiltersService::new(instruments)
}
