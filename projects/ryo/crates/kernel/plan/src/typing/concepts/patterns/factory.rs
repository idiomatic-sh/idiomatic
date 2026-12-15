//! Construct the component behind its contract.
use super::interface::PatternsServicePort;
use super::service::PatternTypingService;
use instrumentation::Instruments;

/// Bind the query's recorder and direct dependencies.
pub(crate) fn new(instruments: &impl Instruments) -> impl PatternsServicePort {
    PatternTypingService::new(instruments)
}
