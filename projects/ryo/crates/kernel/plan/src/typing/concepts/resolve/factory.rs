//! Construct the component behind its contract.

use super::interface::ResolveServicePort;
use instrumentation::Instruments;

/// Bind the query's recorder and direct dependencies.
pub(crate) fn new(instruments: &impl Instruments) -> impl ResolveServicePort {
    super::service::ResolveService::new(instruments)
}
