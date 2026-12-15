//! Construct the worker's call argument reader service.
use super::interface::CallArgumentReaderServicePort;
use super::service::CallArgumentReaderService;
use crate::domain::file_view::interface::FileViewServicePort;
use crate::domain::name_facts::interface::NameFactsServicePort;
use crate::domain::syntax_reading::interface::SyntaxReadingServicePort;
use ryo_language::Instruments;

/// Bind the worker recorder and selected inputs.
pub(crate) fn new<I>(
    instruments: I,
    views: impl FileViewServicePort<Instruments = I>,
    syntax: impl SyntaxReadingServicePort<Instruments = I>,
    names: impl NameFactsServicePort<Instruments = I>,
) -> impl CallArgumentReaderServicePort<Instruments = I>
where
    I: Instruments,
{
    CallArgumentReaderService::new(instruments, views, syntax, names)
}
