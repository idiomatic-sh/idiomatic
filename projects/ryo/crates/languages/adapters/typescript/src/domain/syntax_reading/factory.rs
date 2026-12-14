//! Construct the worker's syntax reading service.

use super::interface::SyntaxReadingServicePort;

/// Bind the worker recorder and selected inputs.
pub(crate) fn new<I>(
    instruments: I,
    views: impl crate::domain::file_view::interface::FileViewServicePort,
) -> impl SyntaxReadingServicePort
where
    I: ryo_language::Instruments,
{
    super::service::SyntaxReadingService::new(instruments, views)
}
