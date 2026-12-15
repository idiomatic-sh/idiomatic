//! Select the worker's frame installation policy.
use super::interface::EvaluateServicePort;
use super::service::EvaluateService;
use instrumentation::Instruments;

/// Record installations with the worker's observer.
pub(crate) fn new<I: Instruments>(instruments: I) -> impl EvaluateServicePort + Sync {
    EvaluateService::new(instruments)
}
