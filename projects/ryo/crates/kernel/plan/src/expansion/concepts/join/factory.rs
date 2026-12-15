//! Construct the component behind its contract.
use super::interface::JoinServicePort;
use super::service::JoinService;
use crate::expansion::concepts::fragment_statements::interface::FragmentStatementsServicePort;
use crate::expansion::concepts::select_conditions::interface::SelectConditionsServicePort;
use instrumentation::Instruments;

/// Bind the caller’s recorder and selected collaborators.
pub(crate) fn new(
    instruments: impl Instruments,
    conditions: impl SelectConditionsServicePort,
    fragments: impl FragmentStatementsServicePort,
) -> impl JoinServicePort {
    JoinService::new(instruments, conditions, fragments)
}
