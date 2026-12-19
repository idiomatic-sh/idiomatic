//! Bind the caller's recorder for notes.
use super::interface::NotesServicePort;
use super::service::NotesService;
use instrumentation::Instruments;
/// Create the notes service on the selected worker.
pub fn new(instruments: impl Instruments) -> impl NotesServicePort + Clone {
    NotesService::new(instruments)
}
