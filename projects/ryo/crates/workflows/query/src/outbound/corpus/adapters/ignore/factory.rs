//! Construct the ignore adapter behind the corpus port.
use super::adapter::CorpusIgnoreAdapter;
use super::types::ObservedEntriesCache;
use crate::outbound::corpus::interface::CorpusOutboundPort;
use crate::outbound::corpus::types::{CorpusFile, SkippedDirectories};
use instrumentation::Instruments;
use ryo_language::RootPath;
use std::borrow::Borrow;

/// Bind the caller's inputs to the ignore adapter.
#[must_use = "use the constructed corpus port"]
pub(crate) fn new<I, C>(
    root: RootPath,
    beside: Vec<CorpusFile>,
    skipped: SkippedDirectories,
    observations: C,
    instruments: I,
) -> impl CorpusOutboundPort
where
    I: Instruments,
    C: Borrow<ObservedEntriesCache> + Send + Sync,
{
    CorpusIgnoreAdapter::new(root, beside, skipped, observations, instruments)
}
