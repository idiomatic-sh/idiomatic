//! Factory constructing a profiled `TrieDispatchServicePort`.

use super::interface::TrieDispatchServicePort;
use super::service::TrieDispatchService;
use instrumentation::Instruments;

/// Construct a new `TrieDispatchServicePort` bound to `instruments`.
pub fn new<I>(instruments: I) -> impl TrieDispatchServicePort
where
    I: Instruments,
{
    TrieDispatchService::new(instruments)
}
