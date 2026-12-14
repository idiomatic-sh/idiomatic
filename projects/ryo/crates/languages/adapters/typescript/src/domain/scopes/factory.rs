//! Construct the worker's scopes service.

use super::interface::ScopesServicePort;

/// Bind the worker recorder and selected inputs.
pub(crate) fn new<I>(
    instruments: I,
    views: impl crate::domain::file_view::interface::FileViewServicePort<Instruments = I>,
    syntax: impl crate::domain::syntax_reading::interface::SyntaxReadingServicePort<Instruments = I>,
    names: impl crate::domain::name_facts::interface::NameFactsServicePort<Instruments = I>,
) -> impl ScopesServicePort<Instruments = I>
where
    I: ryo_language::Instruments,
{
    super::service::ScopesService::new(instruments, views, syntax, names)
}
