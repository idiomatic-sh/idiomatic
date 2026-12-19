//! Select the built-in base, literal rows, and union output writers with one recorder.
use super::interface::OutputPoliciesServicePort;
use super::service::OutputPoliciesService;
use instrumentation::Instruments;

/// Bind the built-in base, literal rows, and union writers to one worker recorder.
pub fn new<I>(instruments: I) -> impl OutputPoliciesServicePort<Kit = I> + Clone + Send + Sync
where
    I: Instruments,
{
    OutputPoliciesService::new(instruments)
}
