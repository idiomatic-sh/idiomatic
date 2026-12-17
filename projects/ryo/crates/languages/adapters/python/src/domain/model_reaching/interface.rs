//! The `model_reaching` concept's interface.

use super::types::{FlowReadState, FlowSource, ReachModel};
use crate::domain::model::types::BindingStep;
use crate::domain::model_frames::types::{FrameCode, FrameModel};
use crate::domain::model_names::types::NameCode;
use ryo_language::Position;

/// The `model_reaching` concept interface.
pub(crate) trait ModelReachingServicePort: ListMutationsServicePort {
    /// Forgets the file's candidates and mutations, keeping the buffers.
    fn clear(&self, model: &mut ReachModel);

    /// The definitions of `name` that can reach `reference` at this point of the schedule, left in the model's candidates, and what
    /// they amount to. A deletion unbinds the name in the namespace it binds in, and only there (Language Reference 4.2.2, 7.5:
    /// deletion is a binding operation, so a name a function deletes is local to it): it is never looked up around it.
    fn reach(
        &self,
        model: &mut ReachModel,
        frames: &FrameModel,
        source: FlowSource<'_, '_, '_>,
        frame: FrameCode,
        step: BindingStep,
        name: NameCode,
    ) -> FlowReadState;

    /// Widens what reaches the read `reference` by what a loop or a handler around it leaves open: a binding later in a loop's body
    /// can reach a read earlier in it, and a binding anywhere in a `try` body can reach its handlers.
    fn refine(
        &self,
        model: &mut ReachModel,
        source: FlowSource<'_, '_, '_>,
        reference: Position,
        phase: Position,
        name: NameCode,
        state: FlowReadState,
    ) -> FlowReadState;
}

/// Index mutations for loop and exception-handler refinement.
pub(crate) trait ListMutationsServicePort {
    /// Lists, per name of each namespace, the steps that bind or unbind it.
    fn list_mutations(&self, model: &mut ReachModel, source: FlowSource<'_, '_, '_>);
}
