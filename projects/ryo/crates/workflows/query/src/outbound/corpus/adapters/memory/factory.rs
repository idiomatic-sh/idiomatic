//! Construct the memory adapter behind the corpus port.
use super::adapter::CorpusMemoryAdapter;
use super::types::UnknownObservations;
use crate::outbound::corpus::interface::CorpusOutboundPort;
use crate::outbound::corpus::types::CorpusFile;
use instrumentation::Instruments;
use ryo_language::author::types::GivenProjectInventory;
use std::sync::Arc;

/// Bind the caller's inputs to the memory adapter.
#[must_use = "use the constructed corpus port"]
pub(crate) fn new<I>(
    files: Vec<CorpusFile>,
    inventory: GivenProjectInventory,
    instruments: I,
) -> impl CorpusOutboundPort
where
    I: Instruments,
{
    CorpusMemoryAdapter::new(
        files,
        inventory,
        Arc::new(UnknownObservations::default()),
        instruments,
    )
}
