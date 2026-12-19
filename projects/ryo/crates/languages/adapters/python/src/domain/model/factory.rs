//! Select the measured key-table policy for one Python worker.
use super::interface::ModelServicePort;
use super::service::ModelService;
use ryo_language::Instruments;

/// Bind table capacity and refusal handling to the worker kit.
pub(crate) fn new(instruments: impl Instruments) -> impl ModelServicePort + Clone {
    ModelService::new(instruments)
}
