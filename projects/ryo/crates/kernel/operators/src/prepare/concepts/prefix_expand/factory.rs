//! Register matchers and apply unary projections to syntax chains.
use super::interface::PrefixExpandServicePort;
use super::service::PrefixExpandService;
use crate::prepare::concepts::prefix_anchors::interface::PrefixAnchorsServicePort;
use crate::prepare::concepts::prefix_predicates::interface::PrefixPredicatesServicePort;
use instrumentation::Instruments;
use ryo_symbols::lookup::interface::LookupServicePort;

/// Retain the stages chosen by the caller for prefix compilation.
pub fn new<I, W, C, A>(
    instruments: I,
    words: W,
    predicates: C,
    anchors: A,
) -> impl PrefixExpandServicePort
where
    I: Instruments,
    W: LookupServicePort,
    C: PrefixPredicatesServicePort,
    A: PrefixAnchorsServicePort,
{
    PrefixExpandService::new(instruments, words, predicates, anchors)
}
