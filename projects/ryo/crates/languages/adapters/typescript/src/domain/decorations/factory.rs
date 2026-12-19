//! Construct the worker's decorations service.
use super::interface::DecorationsServicePort;
use super::service::DecorationsService;
use crate::domain::file_view::interface::FileViewServicePort;
use crate::domain::name_facts::interface::NameFactsServicePort;
use crate::domain::syntax_reading::interface::SyntaxReadingServicePort;
use crate::domain::word_assembly::interface::WordAssemblyServicePort;
use ryo_language::Instruments;

/// Bind the worker recorder and selected inputs.
pub(crate) fn new<I>(
    instruments: I,
    views: impl FileViewServicePort<Instruments = I>,
    syntax: impl SyntaxReadingServicePort<Instruments = I>,
    names: impl NameFactsServicePort<Instruments = I>,
    assembly: impl WordAssemblyServicePort<Instruments = I>,
) -> impl DecorationsServicePort<Instruments = I>
where
    I: Instruments,
{
    DecorationsService::new(instruments, views, syntax, names, assembly)
}
