//! Construct the component behind its contract.

use super::interface::ChecksServicePort;
use instrumentation::Instruments;

/// Bind the query's recorder and direct dependencies.
pub(crate) fn new(instruments: &impl Instruments) -> impl ChecksServicePort {
    super::service::ChecksService::new(instruments)
}
