//! Attach positive or negative probes to retained syntax chains.
use super::interface::PrefixSemijoinsServicePort;
use super::service::PrefixSemijoinsService;
use crate::prepare::concepts::prefix_patterns::interface::PrefixPatternsServicePort;
use crate::prepare::concepts::prefix_probes::interface::PrefixProbesServicePort;
use instrumentation::Instruments;

/// Borrow the worker context for one compilation.
pub(crate) fn new<'a, I, P, B>(
    instruments: &'a I,
    patterns: &'a P,
    probes: B,
) -> impl PrefixSemijoinsServicePort + Clone
where
    I: Instruments,
    P: PrefixPatternsServicePort,
    B: PrefixProbesServicePort + Clone,
{
    PrefixSemijoinsService::new(instruments, patterns, probes)
}
