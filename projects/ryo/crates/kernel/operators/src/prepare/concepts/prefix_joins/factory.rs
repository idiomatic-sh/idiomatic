//! Resolve and merge a pair of syntax chains.
use super::interface::PrefixJoinsServicePort;
use super::service::PrefixJoinsService;
use crate::prepare::concepts::prefix_patterns::interface::PrefixPatternsServicePort;
use crate::prepare::concepts::prefix_semijoins::interface::PrefixSemijoinsServicePort;
use instrumentation::Instruments;

/// Retain the stages chosen by the caller for prefix compilation.
pub fn new<I, P, S>(instruments: I, patterns: P, semijoins: S) -> impl PrefixJoinsServicePort
where
    I: Instruments,
    P: PrefixPatternsServicePort,
    S: PrefixSemijoinsServicePort,
{
    PrefixJoinsService::new(instruments, patterns, semijoins)
}
