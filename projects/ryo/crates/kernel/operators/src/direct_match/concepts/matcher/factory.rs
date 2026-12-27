//! Factory for the direct-pull structural matcher.

use super::interface::MatcherServicePort;
use super::service::MatcherService;
use instrumentation::Instruments;

/// Construct a measured `MatcherServicePort`.
pub fn new<I>(instruments: I) -> impl MatcherServicePort
where
    I: Instruments,
{
    MatcherService::new(instruments)
}
