//! Construct the worker's name facts service.
use super::interface::NameFactsServicePort;
use super::service::NameFactsService;
use crate::domain::file_view::interface::FileViewServicePort;
use crate::domain::syntax_reading::interface::SyntaxReadingServicePort;
use crate::domain::word_assembly::interface::WordAssemblyServicePort;
use ryo_language::Instruments;

/// Bind the worker recorder and selected inputs.
pub(crate) fn new<I>(
    instruments: I,
    views: impl FileViewServicePort<Instruments = I>,
    syntax: impl SyntaxReadingServicePort<Instruments = I>,
    assembly: impl WordAssemblyServicePort<Instruments = I>,
) -> impl NameFactsServicePort<Instruments = I>
where
    I: Instruments,
{
    NameFactsService::new(instruments, views, syntax, assembly)
}
