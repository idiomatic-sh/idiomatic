//! Select syntax predicates for prefix compilation.
use super::interface::PrefixPredicatesServicePort;
use super::service::PrefixPredicatesService;
use instrumentation::Instruments;

/// Construct the predicates stage with the caller's dependencies.
pub fn new<I>(instruments: I) -> impl PrefixPredicatesServicePort + Clone
where
    I: Instruments,
{
    PrefixPredicatesService::new(instruments)
}
