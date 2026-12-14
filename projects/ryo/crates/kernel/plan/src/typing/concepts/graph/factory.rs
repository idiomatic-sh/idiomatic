//! Construct the component behind its contract.

use super::interface::GraphServicePort;
use instrumentation::Instruments;

/// Bind the query's recorder and direct dependencies.
pub(crate) fn new(instruments: &impl Instruments) -> impl GraphServicePort {
    super::service::GraphService::new(instruments)
}
