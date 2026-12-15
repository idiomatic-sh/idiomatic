//! Construct the component behind its contract.
use super::interface::ExpressionsServicePort;
use super::service::ExpressionsService;
use instrumentation::Instruments;

/// Bind the caller's recorder and immediate dependencies.
pub(crate) fn new(instruments: impl Instruments) -> impl ExpressionsServicePort + Clone {
    ExpressionsService::new(instruments)
}
