//! Bind the worker's reaching pass.
use super::interface::ModelReachingServicePort;
use super::service::ModelReachingService;
use crate::domain::model_declarations::interface::ModelDeclarationsServicePort;
use crate::domain::model_definitions::interface::ModelDefinitionsServicePort;
use crate::domain::model_frames::interface::FrameLookupServicePort;
use crate::domain::model_lexical::interface::ModelLexicalServicePort;
use crate::domain::model_names::interface::ModelNamesServicePort;
use ryo_language::Instruments;

/// Keep the selected operations and recorder across files.
pub(crate) fn new<I>(
    lexical: impl ModelLexicalServicePort + Clone + Send + Sync + 'static,
    definitions: impl ModelDefinitionsServicePort + Clone + Send + Sync + 'static,
    declarations: impl ModelDeclarationsServicePort + Clone + Send + Sync + 'static,
    frames: impl FrameLookupServicePort + Clone + Send + Sync + 'static,
    names: impl ModelNamesServicePort + Clone + Send + Sync + 'static,
    instruments: I,
) -> impl ModelReachingServicePort + Clone + Send + Sync + 'static
where
    I: Instruments,
{
    ModelReachingService::new(
        lexical,
        definitions,
        declarations,
        frames,
        names,
        instruments,
    )
}
