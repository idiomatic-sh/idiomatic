//! Construct the worker's resolutions service.

use super::interface::ResolutionsServicePort;

/// Bind the worker recorder and selected inputs.
pub(crate) fn new<I>(
    instruments: I,
    views: impl crate::domain::file_view::interface::FileViewServicePort,
    syntax: impl crate::domain::syntax_reading::interface::SyntaxReadingServicePort,
    names: impl crate::domain::name_facts::interface::NameFactsServicePort,
    bindings: impl crate::domain::bindings::interface::BindingsServicePort,
) -> impl ResolutionsServicePort
where
    I: ryo_language::Instruments,
{
    super::service::ResolutionsService::new(instruments, views, syntax, names, bindings)
}
