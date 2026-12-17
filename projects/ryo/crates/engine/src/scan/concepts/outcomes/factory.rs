//! Construct the selected split-rule publication policy.
use super::interface::OutcomesServicePort;
use super::service::OutcomesService;
use instrumentation::Instruments;

/// Bind the caller's recorder for all frontiers on this worker.
pub fn new(instruments: impl Instruments) -> impl OutcomesServicePort {
    OutcomesService::new(instruments)
}
