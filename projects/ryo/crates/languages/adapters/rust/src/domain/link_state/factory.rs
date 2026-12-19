//! Select the Rust link state policy for this worker.
use super::interface::LinkStateServicePort;
use super::service::LinkStateService;
use ryo_language::Instruments;

/// Bind the caller's recorder for the lifetime of this project reader.
#[must_use = "creates the project reader"]
pub(crate) fn new(instruments: impl Instruments) -> impl LinkStateServicePort {
    LinkStateService::new(instruments)
}
