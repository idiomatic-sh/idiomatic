//! Construct the component behind its contract.
use super::interface::SelectServicePort;
use super::service::SelectService;
use crate::typing::concepts::conditions::interface::ConditionsServicePort;
use crate::typing::concepts::resolve::interface::ResolveServicePort;
use instrumentation::Instruments;

/// Bind the query's recorder and direct dependencies.
pub(crate) fn new(
    instruments: &impl Instruments,
    sources: impl ResolveServicePort,
    conditions: impl ConditionsServicePort,
) -> impl SelectServicePort {
    SelectService::new(instruments, sources, conditions)
}
