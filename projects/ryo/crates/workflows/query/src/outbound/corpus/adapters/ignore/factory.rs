//! Construct the ignore adapter behind the corpus port.
use super::adapter::CorpusIgnoreAdapter;
use super::types::ObservedEntriesCache;
use crate::outbound::corpus::interface::CorpusOutboundPort;
use crate::outbound::corpus::types::{CorpusFile, SkippedDirectories};
use instrumentation::Instruments;
use ryo_language::author::types::RootPath;

/// Bind the caller's inputs to the ignore adapter.
#[must_use = "use the constructed corpus port"]
pub(crate) fn new<I>(
    root: RootPath,
    beside: Vec<CorpusFile>,
    skipped: SkippedDirectories,
    instruments: I,
) -> impl CorpusOutboundPort
where
    I: Instruments,
{
    CorpusIgnoreAdapter::new(
        root,
        beside,
        skipped,
        ObservedEntriesCache::default(),
        instruments,
    )
}
