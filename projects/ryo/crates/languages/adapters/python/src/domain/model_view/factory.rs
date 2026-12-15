//! Construct the model view component for one worker.

use crate::domain::model_declarations::types::DeclarationsBuilder;
use crate::domain::model_definitions::types::DefinitionsBuilder;
use crate::domain::model_flow::service::ModelFlowService;
use crate::domain::model_frames::service::ModelFramesService;
use crate::domain::model_lexical::interface::ModelLexical;
use crate::domain::model_lexical::types::LexicalBuilder;
use crate::domain::model_reaching::service::ModelReachingService;
use crate::domain::model_resolution::types::ResolutionBuilder;
use crate::domain::model_schedule::service::ModelScheduleService;

use super::types::ModelBuilder;
use crate::types::{ModelLookups, PythonSemantics, SemanticProvider};
use ryo_language::Instruments;
/// Bind all semantic stages once when linking a Python provider.
pub(crate) fn new<I, L>(
    model: &ModelLookups<I, L>,
) -> <PythonSemantics as SemanticProvider<I>>::Stages<L>
where
    I: Instruments,
    L: ModelLexical<
            Builder<I, <PythonSemantics as SemanticProvider<I>>::Names> = LexicalBuilder<
                I,
                L,
                <PythonSemantics as SemanticProvider<I>>::Names,
            >,
        > + Clone,
{
    let instruments = model.instruments.clone();
    let names = model.names;
    let frames = ModelFramesService::new(instruments.clone());
    let lexical_pass = LexicalBuilder {
        lexical: model.lexical.clone(),
        names,
        instruments: instruments.clone(),
    };
    let declarations_pass = DeclarationsBuilder {
        lexical: model.lexical.clone(),
        binding_scopes: model.declarations.clone(),
        instruments: instruments.clone(),
    };
    let definitions_pass = DefinitionsBuilder {
        lexical: model.lexical.clone(),
        declarations: model.declarations.clone(),
        names,
        instruments: instruments.clone(),
    };
    let resolution_pass = ResolutionBuilder {
        lexical: model.lexical.clone(),
        resolution: model.resolution.clone(),
        instruments: instruments.clone(),
    };
    ModelBuilder {
        lexical: lexical_pass,
        declarations: declarations_pass,
        definitions: definitions_pass,
        resolution: resolution_pass,
        schedule: ModelScheduleService::new(
            model.lexical.clone(),
            model.definitions.clone(),
            instruments.clone(),
        ),
        flow: ModelFlowService::new(
            model.lexical.clone(),
            model.definitions.clone(),
            model.declarations.clone(),
            frames.clone(),
            ModelReachingService::new(
                model.lexical.clone(),
                model.definitions.clone(),
                model.declarations.clone(),
                frames,
                names,
                instruments.clone(),
            ),
            instruments.clone(),
        ),
        names,
        routing: model.definitions.clone(),
        instruments,
    }
}
