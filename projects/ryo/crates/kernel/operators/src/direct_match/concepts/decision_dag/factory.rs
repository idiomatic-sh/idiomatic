//! Factory constructing a profiled `DecisionDagServicePort`.

use super::interface::DecisionDagServicePort;
use super::service::DecisionDagService;
use instrumentation::Instruments;

/// Construct a new `DecisionDagServicePort` bound to `instruments`.
pub fn new<I>(instruments: I) -> impl DecisionDagServicePort
where
    I: Instruments,
{
    DecisionDagService::new(instruments)
}
