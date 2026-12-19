//! Construct the component behind its contract.
use super::interface::CompletenessServicePort;
use super::service::CompletenessService;
use instrumentation::Instruments;

/// Bind the selected recorder for classification.
pub fn new<I>(instruments: I) -> impl CompletenessServicePort + Clone
where
    I: Instruments,
{
    CompletenessService::new(instruments)
}
