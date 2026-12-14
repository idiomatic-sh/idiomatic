//! Construct the worker's expression shapes service.

use super::interface::ExpressionShapesServicePort;

/// Bind the worker recorder and selected inputs.
pub(crate) fn new<I>(
    instruments: I,
    views: impl crate::domain::file_view::interface::FileViewServicePort<Instruments = I>,
    syntax: impl crate::domain::syntax_reading::interface::SyntaxReadingServicePort<Instruments = I>,
    names: impl crate::domain::name_facts::interface::NameFactsServicePort<Instruments = I>,
    model: impl crate::domain::model::interface::ModelServicePort<Instruments = I>,
    keys: impl ryo_language::Keys + Clone + Send + Sync + 'static,
) -> impl ExpressionShapesServicePort<Instruments = I>
where
    I: ryo_language::Instruments,
{
    super::service::ExpressionShapesService::new(instruments, views, syntax, names, model, keys)
}
