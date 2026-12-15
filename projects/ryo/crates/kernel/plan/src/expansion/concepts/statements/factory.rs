//! Construct the component behind its contract.
use super::interface::StatementsServicePort;
use super::service::StatementsService;
use crate::expansion::concepts::select_conditions::interface::SelectConditionsServicePort;
use instrumentation::Instruments;

/// Bind the caller’s recorder and selected collaborators.
pub(crate) fn new(
    instruments: impl Instruments,
    conditions: impl SelectConditionsServicePort,
) -> impl StatementsServicePort {
    StatementsService::new(instruments, conditions)
}
