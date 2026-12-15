//! Construct the component behind its contract.
use super::interface::PackServicePort;
use super::service::PackService;
use crate::expansion::concepts::state::interface::StateServicePort;
use instrumentation::Instruments;

/// Bind the caller’s recorder and selected collaborators.
pub(crate) fn new(
    instruments: impl Instruments,
    scopes: impl StateServicePort,
) -> impl PackServicePort {
    PackService::new(instruments, scopes)
}
