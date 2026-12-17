//! Bind the worker's flow pass.
use super::interface::ModelFlowServicePort;
use super::service::ModelFlowService;
use crate::domain::model_declarations::interface::ModelDeclarationsServicePort;
use crate::domain::model_definitions::interface::ModelDefinitionsServicePort;
use crate::domain::model_frames::interface::ModelFramesServicePort;
use crate::domain::model_lexical::interface::ModelLexicalServicePort;
use crate::domain::model_reaching::interface::ModelReachingServicePort;
use ryo_language::Instruments;

/// Keep the selected operations and recorder across files.
pub(crate) fn new<I>(
    lexical: impl ModelLexicalServicePort + Clone + Send + Sync + 'static,
    definitions: impl ModelDefinitionsServicePort + Clone + Send + Sync + 'static,
    declarations: impl ModelDeclarationsServicePort + Clone + Send + Sync + 'static,
    frames: impl ModelFramesServicePort + Clone + Send + Sync + 'static,
    reaching: impl ModelReachingServicePort + Clone + Send + Sync + 'static,
    instruments: I,
) -> impl ModelFlowServicePort + Clone + Send + Sync + 'static
where
    I: Instruments,
{
    ModelFlowService::new(
        lexical,
        definitions,
        declarations,
        frames,
        reaching,
        instruments,
    )
}
