//! Factory constructing a profiled `ScreenerServicePort`.

use super::interface::ScreenerServicePort;
use super::service::ScreenerService;
use crate::direct_match::concepts::evaluator::interface::EvaluatorServicePort;
use instrumentation::Instruments;

/// Construct a new `ScreenerServicePort` bound to `eval` and `instruments`.
pub fn new<E, I>(eval: E, instruments: I) -> impl ScreenerServicePort
where
    E: EvaluatorServicePort,
    I: Instruments,
{
    ScreenerService::new(eval, instruments)
}
