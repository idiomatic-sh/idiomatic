//! Construct the component behind its contract.
use super::interface::ConditionsServicePort;
use super::service::ConditionTypingService;
use instrumentation::Instruments;

/// Bind the query's recorder and direct dependencies.
pub(crate) fn new(instruments: &impl Instruments) -> impl ConditionsServicePort {
    ConditionTypingService::new(instruments)
}
