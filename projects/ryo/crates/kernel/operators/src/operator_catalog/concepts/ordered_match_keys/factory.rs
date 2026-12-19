//! Construct the worker's ordered key merger.
use super::interface::OrderedMatchKeysServicePort;
use super::service::OrderedMatchKeysService;
use instrumentation::Instruments;

/// Consume each matching right row at most once.
pub fn new<I>(kit: I) -> impl OrderedMatchKeysServicePort + Clone + Send + Sync
where
    I: Instruments,
{
    OrderedMatchKeysService::new(kit)
}
