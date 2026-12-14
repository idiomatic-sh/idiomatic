//! Construct the worker's resolutions service.

use super::interface::ResolutionsServicePort;

/// Bind the worker recorder and selected inputs.
pub(crate) fn new<I>(
    instruments: I,
    views: impl crate::domain::file_view::interface::FileViewServicePort<Instruments = I>,
    syntax: impl crate::domain::syntax_reading::interface::SyntaxReadingServicePort<Instruments = I>,
    names: impl crate::domain::name_facts::interface::NameFactsServicePort<Instruments = I>,
    bindings: impl crate::domain::bindings::interface::BindingsServicePort<Instruments = I>,
) -> impl ResolutionsServicePort<Instruments = I>
where
    I: ryo_language::Instruments,
{
    super::service::ResolutionsService::new(instruments, views, syntax, names, bindings)
}
