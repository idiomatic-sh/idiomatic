//! Bind the syntax reader and measuring kit for project-note extraction.
use super::interface::FactNotesServicePort;
use super::service::FactNotesService;
use crate::domain::syntax_reading::interface::SyntaxReadingServicePort;
use ryo_language::Instruments;

/// Construct the worker's import-note extractor.
pub(crate) fn new<I>(
    syntax: impl SyntaxReadingServicePort<Instruments = I>,
    instruments: I,
) -> impl FactNotesServicePort
where
    I: Instruments,
{
    FactNotesService::new(syntax, instruments)
}
