//! Factory constructing a profiled `TokenRootsServicePort`.

use super::interface::TokenRootsServicePort;
use super::service::TokenRootsService;
use instrumentation::Instruments;

/// Construct a new `TokenRootsServicePort` bound to `instruments`.
pub fn new<I: Instruments>(instruments: I) -> impl TokenRootsServicePort {
    TokenRootsService::new(instruments)
}
