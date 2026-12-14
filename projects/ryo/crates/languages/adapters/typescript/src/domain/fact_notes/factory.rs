//! Bind the syntax reader and measuring kit for project-note extraction.

use super::interface::FactNotesServicePort;
use crate::domain::syntax_reading::interface::SyntaxReadingServicePort;

/// Construct the worker's import-note extractor.
pub(crate) fn new(
    syntax: impl SyntaxReadingServicePort,
    instruments: impl ryo_language::Instruments,
) -> impl FactNotesServicePort {
    super::service::FactNotesService::new(syntax, instruments)
}
