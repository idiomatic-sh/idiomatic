//! Bind the syntax reader and measuring kit for project-note extraction.

use super::interface::FactNotesServicePort;
use crate::domain::syntax_reading::interface::SyntaxReadingServicePort;

/// Construct the worker's import-note extractor.
pub(crate) fn new<I>(
    syntax: impl SyntaxReadingServicePort<Instruments = I>,
    instruments: I,
) -> impl FactNotesServicePort
where
    I: ryo_language::Instruments,
{
    super::service::FactNotesService::new(syntax, instruments)
}
