//! Construct the worker's imports service.

use super::interface::ImportsServicePort;

/// Bind the worker recorder and selected inputs.
pub(crate) fn new<I>(
    instruments: I,
    views: impl crate::domain::file_view::interface::FileViewServicePort,
    syntax: impl crate::domain::syntax_reading::interface::SyntaxReadingServicePort,
    names: impl crate::domain::name_facts::interface::NameFactsServicePort,
    scopes: impl crate::domain::scopes::interface::ScopesServicePort,
) -> impl ImportsServicePort
where
    I: ryo_language::Instruments,
{
    super::service::ImportsService::new(instruments, views, syntax, names, scopes)
}
