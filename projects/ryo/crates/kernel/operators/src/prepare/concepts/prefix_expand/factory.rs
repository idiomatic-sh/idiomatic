//! Register matchers and apply unary projections to syntax chains.
use super::interface::PrefixExpandServicePort;
use super::service::PrefixExpandService;
use crate::prepare::concepts::prefix_anchors::interface::PrefixAnchorsServicePort;
use crate::prepare::concepts::prefix_predicates::interface::PrefixPredicatesServicePort;
use instrumentation::Instruments;
use ryo_symbols::lookup::interface::LookupServicePort;

/// Borrow the worker context for one compilation.
pub(crate) fn new<'a, I, W, C, A>(
    instruments: &'a I,
    words: &'a W,
    predicates: &'a C,
    anchors: &'a A,
) -> impl PrefixExpandServicePort
where
    I: Instruments,
    W: LookupServicePort,
    C: PrefixPredicatesServicePort,
    A: PrefixAnchorsServicePort,
{
    PrefixExpandService::new(instruments, words, predicates, anchors)
}
