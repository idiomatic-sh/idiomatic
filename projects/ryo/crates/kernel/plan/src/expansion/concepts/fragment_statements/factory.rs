//! Construct the component behind its contract.
use super::interface::FragmentStatementsServicePort;
use super::service::FragmentStatementsService;
use crate::expansion::concepts::select_conditions::interface::SelectConditionsServicePort;
use crate::expansion::concepts::state::interface::StateServicePort;
use instrumentation::Instruments;

/// Bind the caller’s recorder and selected collaborators.
pub(crate) fn new(
    instruments: impl Instruments,
    conditions: impl SelectConditionsServicePort + Clone,
    scopes: impl StateServicePort + Clone,
) -> impl FragmentStatementsServicePort + Clone {
    FragmentStatementsService::new(instruments, conditions, scopes)
}
