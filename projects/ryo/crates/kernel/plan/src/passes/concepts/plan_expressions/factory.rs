//! Construct the component behind its contract.
use super::interface::PlanExpressionsServicePort;
use super::service::PlanExpressionsService;
use instrumentation::Instruments;

/// Bind the caller's recorder and immediate dependencies.
pub(crate) fn new(instruments: impl Instruments) -> impl PlanExpressionsServicePort + Clone {
    PlanExpressionsService::new(instruments)
}
