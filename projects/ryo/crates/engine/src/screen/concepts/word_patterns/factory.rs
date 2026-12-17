//! Construct the component behind its contract.
use super::interface::WordPatternsServicePort;
use super::service::WordPatternsService;
use instrumentation::Instruments;
use ryo_operators::compare::interface::CompareServicePort;

/// Bind the supplied collaborators to the screening scope.
pub fn new<C, I>(compare: C, instruments: I) -> impl WordPatternsServicePort
where
    C: CompareServicePort + Send + Sync,
    I: Instruments,
{
    WordPatternsService::new(compare, instruments)
}
