//! Factory constructing a profiled `TokenRootsServicePort`.

use super::interface::TokenRootsServicePort;
use super::service::TokenRootsService;
use instrumentation::Instruments;

/// Construct a new `TokenRootsServicePort` bound to `instruments`.
pub fn new<I>(instruments: I) -> impl TokenRootsServicePort
where
    I: Instruments,
{
    TokenRootsService::new(instruments)
}
