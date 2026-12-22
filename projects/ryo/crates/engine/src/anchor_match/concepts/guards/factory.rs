//! Bind predicate evaluation to the caller's measurements.
use super::interface::GuardsServicePort;
use super::service::GuardsService;
use instrumentation::Instruments;
/// Select one comparison evaluator.
pub fn new(instruments: impl Instruments) -> impl GuardsServicePort {
    GuardsService::new(instruments)
}
