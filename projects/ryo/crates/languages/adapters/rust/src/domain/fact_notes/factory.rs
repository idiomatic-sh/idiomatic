//! Select the Rust fact notes policy for this worker.
use super::interface::FactNotesServicePort;
use super::service::FactNotesService;
use ryo_language::Instruments;

/// Bind the caller's recorder for the lifetime of this project reader.
#[must_use = "creates the project reader"]
pub(crate) fn new(instruments: impl Instruments) -> impl FactNotesServicePort + Send + Sync {
    FactNotesService::new(instruments)
}
