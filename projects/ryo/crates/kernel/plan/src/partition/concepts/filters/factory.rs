//! Construct the component behind its contract.
use super::interface::FiltersServicePort;
use instrumentation::Instruments;

/// Bind the supplied recorder and direct collaborators.
pub(crate) fn new(instruments: impl Instruments) -> impl FiltersServicePort {
    super::service::FiltersService::new(instruments)
}
