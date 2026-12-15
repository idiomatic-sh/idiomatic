//! Construct the component behind its contract.
use super::service::CompletenessService;
use instrumentation::Instruments;
use ryo_operators::completeness::interface::CompletenessServicePort;

/// Bind the selected recorder for classification.
pub(crate) fn new<I>(instruments: I) -> impl CompletenessServicePort
where
    I: Instruments,
{
    CompletenessService::new(instruments)
}
