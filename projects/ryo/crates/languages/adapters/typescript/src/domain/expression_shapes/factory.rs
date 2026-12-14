//! Construct the worker's expression shapes service.

use super::interface::ExpressionShapesServicePort;

/// Bind the worker recorder and selected inputs.
pub(crate) fn new<I>(
    instruments: I,
    views: impl crate::domain::file_view::interface::FileViewServicePort,
    syntax: impl crate::domain::syntax_reading::interface::SyntaxReadingServicePort,
    names: impl crate::domain::name_facts::interface::NameFactsServicePort,
) -> impl ExpressionShapesServicePort
where
    I: ryo_language::Instruments,
{
    super::service::ExpressionShapesService::new(instruments, views, syntax, names)
}
