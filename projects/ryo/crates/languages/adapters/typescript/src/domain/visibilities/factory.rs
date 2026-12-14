//! Construct the worker's visibilities service.

use super::interface::VisibilitiesServicePort;

/// Bind the worker recorder and selected inputs.
pub(crate) fn new<I>(
    instruments: I,
    views: impl crate::domain::file_view::interface::FileViewServicePort<Instruments = I>,
    syntax: impl crate::domain::syntax_reading::interface::SyntaxReadingServicePort<Instruments = I>,
    names: impl crate::domain::name_facts::interface::NameFactsServicePort<Instruments = I>,
    assembly: impl crate::domain::word_assembly::interface::WordAssemblyServicePort<Instruments = I>,
) -> impl VisibilitiesServicePort<Instruments = I>
where
    I: ryo_language::Instruments,
{
    super::service::VisibilitiesService::new(instruments, views, syntax, names, assembly)
}
