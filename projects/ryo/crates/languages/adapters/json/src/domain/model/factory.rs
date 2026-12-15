//! Bind model resets to the worker's recorder.
use super::interface::ModelServicePort;
use super::service::ModelService;
use ryo_language::Instruments;

/// Retain the same kit for every file.
pub(crate) fn new(instruments: impl Instruments) -> impl ModelServicePort {
    ModelService::new(instruments)
}
