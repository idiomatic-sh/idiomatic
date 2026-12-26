//! Factory constructing a profiled `TrieDispatchServicePort`.

use super::interface::TrieDispatchServicePort;
use super::service::TrieDispatchService;
use instrumentation::Instruments;

/// Construct a new `TrieDispatchServicePort` bound to `instruments`.
pub fn new<I: Instruments>(instruments: I) -> impl TrieDispatchServicePort {
    TrieDispatchService::new(instruments)
}
