//! Attach positive or negative probes to retained syntax chains.
use super::interface::PrefixSemijoinsServicePort;
use super::service::PrefixSemijoinsService;
use crate::prepare::concepts::prefix_patterns::interface::PrefixPatternsServicePort;
use crate::prepare::concepts::prefix_probes::interface::PrefixProbesServicePort;
use instrumentation::Instruments;

/// Retain the stages chosen by the caller for prefix compilation.
pub fn new<I, P, B>(
    instruments: I,
    patterns: P,
    probes: B,
) -> impl PrefixSemijoinsServicePort + Clone
where
    I: Instruments,
    P: PrefixPatternsServicePort + Clone,
    B: PrefixProbesServicePort + Clone,
{
    PrefixSemijoinsService::new(instruments, patterns, probes)
}
