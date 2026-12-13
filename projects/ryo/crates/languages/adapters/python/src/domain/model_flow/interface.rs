//! The `model_flow` concept's interface.

use super::types::{FlowContext, FlowModel};
use crate::domain::model::types::BindingStep;
use crate::domain::model_frames::types::FrameCode;
use crate::domain::model_reaching::types::FlowSource;
use ryo_language::Integer;

/// The `model_flow` concept interface.
pub(crate) trait ModelFlow: BuildFlow + FlowActions {
    /// Lists the reads by the name each reads, in evaluation order under one name: one sort of the reads, made once for a file.
    fn list_reads(&self, model: &mut FlowModel);

    /// Lists the shadows by the binding of each, in evaluation order under one binding: one sort of the shadows, made once for a
    /// file.
    fn list_shadows(&self, model: &mut FlowModel);

    /// Lists the reads by the name expression of each: one sort of the reads, made once for a file.
    fn list_reads_by_node(&self, model: &mut FlowModel);
}

/// Builds the file's flow model.
pub(crate) trait BuildFlow {
    /// Interprets the schedule of one file. A schedule whose phases or alternatives do not pair up leaves the flow incomplete.
    fn build(&self, model: &mut FlowModel, source: FlowSource<'_, '_, '_>);
}

/// Name actions observed during one frame traversal.
pub(crate) trait FlowActions {
    /// Interprets one step that is about a name: records its event, then what it reads or changes.
    fn observe(
        &self,
        model: &mut FlowModel,
        source: FlowSource<'_, '_, '_>,
        frame: FrameCode,
        step: BindingStep,
        ordinal: Integer,
        reading: FlowContext,
    );
}
