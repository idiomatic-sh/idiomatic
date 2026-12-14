//! Construct the worker's call argument reader service.

use super::interface::CallArgumentReaderServicePort;

/// Bind the worker recorder and selected inputs.
pub(crate) fn new<I>(
    instruments: I,
    views: impl crate::domain::file_view::interface::FileViewServicePort<Instruments = I>,
    syntax: impl crate::domain::syntax_reading::interface::SyntaxReadingServicePort<Instruments = I>,
    names: impl crate::domain::name_facts::interface::NameFactsServicePort<Instruments = I>,
) -> impl CallArgumentReaderServicePort<Instruments = I>
where
    I: ryo_language::Instruments,
{
    super::service::CallArgumentReaderService::new(instruments, views, syntax, names)
}
