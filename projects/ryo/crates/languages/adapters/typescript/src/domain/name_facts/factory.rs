//! Construct the worker's name facts service.

use super::interface::NameFactsServicePort;

/// Bind the worker recorder and selected inputs.
pub(crate) fn new<I>(
    instruments: I,
    views: impl crate::domain::file_view::interface::FileViewServicePort,
    syntax: impl crate::domain::syntax_reading::interface::SyntaxReadingServicePort,
) -> impl NameFactsServicePort
where
    I: ryo_language::Instruments,
{
    super::service::NameFactsService::new(instruments, views, syntax)
}
