//! Construct the component behind its contract.
use super::{interface::LastReaderServicePort, service::LastReaderService};
use instrumentation::Instruments;
/// Bind the selected collaborators for cross-file evaluation.
pub fn new<I>(instruments: I) -> impl LastReaderServicePort
where
    I: Instruments,
{
    LastReaderService::new(instruments)
}
