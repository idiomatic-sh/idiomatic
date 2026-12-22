//! Bind measurements to comment evaluation.
use super::interface::DirectivesServicePort;
use super::service::DirectivesService;
use instrumentation::Instruments;
/// Create one directive evaluator.
pub fn new(instruments: impl Instruments) -> impl DirectivesServicePort {
    DirectivesService::new(instruments)
}
