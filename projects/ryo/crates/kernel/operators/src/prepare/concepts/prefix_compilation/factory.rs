//! Compile syntax prefixes for one bound program.
use super::interface::PrefixCompilationServicePort;
use super::service::PrefixCompilationService;
use crate::prepare::concepts::prefix_anchors::interface::PrefixAnchorsServicePort;
use crate::prepare::concepts::prefix_expand::interface::PrefixExpandServicePort;
use crate::prepare::concepts::prefix_joins::interface::PrefixJoinsServicePort;
use crate::prepare::concepts::prefix_patterns::interface::PrefixPatternsServicePort;
use crate::prepare::concepts::prefix_probes::interface::PrefixProbesServicePort;
use crate::prepare::concepts::prefix_semijoins::interface::PrefixSemijoinsServicePort;
use instrumentation::Instruments;

/// Retain the stages chosen by the caller for prefix compilation.
pub fn new<I, P, A, B, S, J, E>(
    instruments: I,
    patterns: P,
    anchors: A,
    probes: B,
    semijoins: S,
    joins: J,
    expand: E,
) -> impl PrefixCompilationServicePort
where
    I: Instruments,
    P: PrefixPatternsServicePort,
    A: PrefixAnchorsServicePort,
    B: PrefixProbesServicePort,
    S: PrefixSemijoinsServicePort,
    J: PrefixJoinsServicePort,
    E: PrefixExpandServicePort,
{
    PrefixCompilationService::new(
        instruments,
        patterns,
        anchors,
        probes,
        semijoins,
        joins,
        expand,
    )
}
