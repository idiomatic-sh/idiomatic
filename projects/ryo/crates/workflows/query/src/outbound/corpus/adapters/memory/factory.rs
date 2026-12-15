//! Construct the memory adapter behind the corpus port.
use super::adapter::CorpusMemoryAdapter;
use super::types::UnknownObservations;
use crate::outbound::corpus::interface::CorpusOutboundPort;
use crate::outbound::corpus::types::CorpusFile;
use instrumentation::Instruments;
use ryo_language::GivenProjectInventory;
use std::borrow::Borrow;

/// Bind the caller's inputs to the memory adapter.
#[must_use = "use the constructed corpus port"]
pub(crate) fn new<I, C>(
    files: Vec<CorpusFile>,
    inventory: GivenProjectInventory,
    observations: C,
    instruments: I,
) -> impl CorpusOutboundPort
where
    I: Instruments,
    C: Borrow<UnknownObservations> + Send + Sync,
{
    CorpusMemoryAdapter::new(files, inventory, observations, instruments)
}
