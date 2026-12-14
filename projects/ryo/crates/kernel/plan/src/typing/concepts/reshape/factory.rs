//! Construct the component behind its contract.

use super::interface::ReshapeServicePort;
use instrumentation::Instruments;

/// Bind the query's recorder and direct dependencies.
pub(crate) fn new(instruments: &impl Instruments) -> impl ReshapeServicePort {
    super::service::ReshapeService::new(instruments)
}
