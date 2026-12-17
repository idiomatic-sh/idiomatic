//! Construct the collector for the selected project entry source.

use super::interface::ProjectEntryServicePort;
use super::service::ProjectEntryService;
use instrumentation::Instruments;

/// Use the linked project's recorder for the lifetime of its borrowed entry writer.
pub fn new(instruments: impl Instruments) -> impl ProjectEntryServicePort {
    ProjectEntryService::new(instruments)
}
