//! Construct the collector for the selected project entry source.

use super::interface::{ProjectEntryServicePort, ProjectEntrySource};
use super::service::ProjectEntryService;
use instrumentation::Instruments;

/// Use the linked project's recorder for the lifetime of its borrowed entry writer.
pub(crate) fn new<'a, I, P>(
    instruments: &'a I,
    source: ProjectEntrySource<'a, P>,
) -> impl ProjectEntryServicePort + 'a
where
    I: Instruments,
    P: ?Sized,
{
    ProjectEntryService::new(instruments, source)
}
