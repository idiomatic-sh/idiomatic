//! Compose the language port from the selected registry and delivery service.
use super::interface::LanguagePortServicePort;
use super::service::LanguagePortService;
use crate::connection::concepts::languages::interface::LanguagesServicePort;
use crate::connection::concepts::project_rows::interface::ProjectRowsServicePort;
use instrumentation::Instruments;

/// Keep validated delivery separate from provider output.
pub fn new<L: LanguagesServicePort, R: ProjectRowsServicePort + Send + Sync, I: Instruments>(
    languages: L,
    delivery: R,
    instruments: I,
) -> impl LanguagePortServicePort<Walk = L::Walk, Project = L::Project, Instruments = I> {
    LanguagePortService::new(languages, delivery, instruments)
}
