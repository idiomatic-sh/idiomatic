//! Select the worker's frame installation policy.
use super::interface::EvaluateServicePort;
use super::service::EvaluateService;
use instrumentation::Instruments;

/// Record installations with the worker's observer.
pub fn new<I>(instruments: I) -> impl EvaluateServicePort + Clone + Send + Sync
where
    I: Instruments,
{
    EvaluateService::new(instruments)
}
