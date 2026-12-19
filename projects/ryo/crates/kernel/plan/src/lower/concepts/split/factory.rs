//! Split operations for the selected lowering graph.
use super::interface::SplitServicePort;
use super::service::SplitService;
use crate::expansion::concepts::state::interface::StateServicePort;
use instrumentation::Instruments;

/// Bind the recorder and selected collaborators.
pub fn new(state: impl StateServicePort, instruments: impl Instruments) -> impl SplitServicePort {
    SplitService::new(state, instruments)
}
