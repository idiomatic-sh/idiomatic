//! Construct the worker's name facts service.

use super::interface::NameFactsServicePort;

/// Bind the worker recorder and selected inputs.
pub(crate) fn new<I>(
    instruments: I,
    views: impl crate::domain::file_view::interface::FileViewServicePort<Instruments = I>,
    syntax: impl crate::domain::syntax_reading::interface::SyntaxReadingServicePort<Instruments = I>,
    assembly: impl crate::domain::word_assembly::interface::WordAssemblyServicePort<Instruments = I>,
) -> impl NameFactsServicePort<Instruments = I>
where
    I: ryo_language::Instruments,
{
    super::service::NameFactsService::new(instruments, views, syntax, assembly)
}
