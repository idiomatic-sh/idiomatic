//! Bind the worker's view pass.
use super::interface::{BindingPasses, ModelViewServicePort};
use super::service::ModelViewService;
use crate::domain::model_declarations::interface::BuildDeclarationsServicePort;
use crate::domain::model_definitions::interface::BuildDefinitionsServicePort;
use crate::domain::model_definitions::interface::ModelDefinitionsServicePort;
use crate::domain::model_flow::interface::ModelFlowServicePort;
use crate::domain::model_lexical::interface::BuildLexicalServicePort;
use crate::domain::model_names::interface::ModelNamesServicePort;
use crate::domain::model_resolution::interface::BuildResolutionServicePort;
use crate::domain::model_schedule::interface::ModelScheduleServicePort;
use ryo_language::Instruments;

/// Keep the selected operations and recorder across files.
pub(crate) fn new<I>(
    passes: BindingPasses<
        impl BuildLexicalServicePort + Clone,
        impl BuildDeclarationsServicePort + Clone,
        impl BuildDefinitionsServicePort + Clone,
        impl BuildResolutionServicePort + Clone,
    >,
    schedule: impl ModelScheduleServicePort + Clone,
    flow: impl ModelFlowServicePort + Clone,
    names: impl ModelNamesServicePort + Clone,
    routing: impl ModelDefinitionsServicePort + Clone,
    instruments: I,
) -> impl ModelViewServicePort<Instruments = I> + Clone
where
    I: Instruments,
{
    ModelViewService::new(passes, schedule, flow, names, routing, instruments)
}
