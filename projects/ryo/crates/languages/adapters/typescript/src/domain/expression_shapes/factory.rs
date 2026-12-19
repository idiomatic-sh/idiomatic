//! Construct the worker's expression shapes service.
use super::interface::ExpressionShapesServicePort;
use super::service::ExpressionShapesService;
use crate::domain::file_view::interface::FileViewServicePort;
use crate::domain::model::interface::ModelServicePort;
use crate::domain::name_facts::interface::NameFactsServicePort;
use crate::domain::syntax_reading::interface::SyntaxReadingServicePort;
use ryo_language::Instruments;
use ryo_language::author::concepts::key_classes::interface::KeyClassesServicePort;
use ryo_language::author::concepts::keys::interface::KeysServicePort as Keys;

/// Bind the worker recorder and selected inputs.
pub(crate) fn new<I>(
    instruments: I,
    views: impl FileViewServicePort<Instruments = I>,
    syntax: impl SyntaxReadingServicePort<Instruments = I>,
    names: impl NameFactsServicePort<Instruments = I>,
    model: impl ModelServicePort<Instruments = I>,
    keys: impl Keys + Clone + Send + Sync + 'static,
    sessions: impl KeyClassesServicePort + Clone + Send + Sync + 'static,
) -> impl ExpressionShapesServicePort<Instruments = I>
where
    I: Instruments,
{
    ExpressionShapesService::new(instruments, views, syntax, names, model, keys, sessions)
}
