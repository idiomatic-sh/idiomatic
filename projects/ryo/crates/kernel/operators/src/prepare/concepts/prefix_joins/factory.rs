//! Resolve and merge a pair of syntax chains.
use super::interface::PrefixJoinsServicePort;
use super::service::PrefixJoinsService;
use crate::prepare::concepts::prefix_patterns::interface::PrefixPatternsServicePort;
use crate::prepare::concepts::prefix_semijoins::interface::PrefixSemijoinsServicePort;
use instrumentation::Instruments;

/// Borrow the worker context for one compilation.
pub(crate) fn new<'a, I, P, S>(
    instruments: &'a I,
    patterns: &'a P,
    semijoins: S,
) -> impl PrefixJoinsServicePort
where
    I: Instruments,
    P: PrefixPatternsServicePort,
    S: PrefixSemijoinsServicePort,
{
    PrefixJoinsService::new(instruments, patterns, semijoins)
}
