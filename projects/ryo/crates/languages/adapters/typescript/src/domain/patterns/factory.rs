//! Construct the worker's patterns service.

use super::interface::PatternsServicePort;

/// Bind the worker recorder and selected inputs.
pub(crate) fn new<I>(
    instruments: I,
    views: impl crate::domain::file_view::interface::FileViewServicePort,
    syntax: impl crate::domain::syntax_reading::interface::SyntaxReadingServicePort,
) -> impl PatternsServicePort
where
    I: ryo_language::Instruments,
{
    super::service::PatternsService::new(instruments, views, syntax)
}
