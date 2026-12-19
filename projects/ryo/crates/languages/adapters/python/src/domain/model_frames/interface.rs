//! The `model_frames` concept's interface.

use super::types::{FrameAction, FrameState};
use super::types::{FrameCode, FrameModel, NameAbsence, Reaching};
use crate::domain::model::types::BindingSchedule;
use crate::domain::model_lexical::types::NamespaceKey;
use ryo_language::{Instruments, Position};

/// The `model_frames` concept interface.
pub(crate) trait ModelFramesServicePort: FrameLookupServicePort {
    /// Recorder shared by every frame in one traversal.
    type Recorder: Instruments;
    /// The operation points belong to the calling worker.
    fn instruments(&self) -> &Self::Recorder;
    /// A traversal uses the same control operations from its first phase to its last.
    type Traversal<'s>: From<(&'s Self, &'s BindingSchedule)> + FrameTraversalServicePort
    where
        Self: 's;
    /// Interpret a schedule into the file's open control stack and name events.
    fn interpret<'s>(
        &'s self,
        schedule: &'s BindingSchedule,
    ) -> impl FrameTraversalServicePort + 's;

    /// Forgets the file's frames, keeping the buffers.
    fn clear(&self, model: &mut FrameModel);

    /// Opens a frame over `parent`.
    fn open(&self, model: &mut FrameModel, parent: Option<FrameCode>) -> FrameCode;

    /// Binds `key` to `definition` alone.
    fn assign(
        &self,
        model: &mut FrameModel,
        frame: FrameCode,
        key: NamespaceKey,
        definition: Position,
        absence: NameAbsence,
    );

    /// Unbinds `key`.
    fn delete(&self, model: &mut FrameModel, frame: FrameCode, key: NamespaceKey);

    /// Records that a wildcard import wrote the namespace of `scope` in `frame`.
    fn wildcard(&self, model: &mut FrameModel, frame: FrameCode, scope: Position);

    /// Joins the arms `arms` into `target`: a name is reached by what reaches it at the end of any arm, and may be absent
    /// when an arm leaves it so.
    fn join(&self, model: &mut FrameModel, target: FrameCode, arms: &[FrameCode]);
}

/// Traversal of a single schedule, from the first frame to completion.
pub(crate) trait FrameTraversalServicePort {
    /// Yield the next name action or completion. Return `None` if the schedule requires a missing
    /// phase task, parent frame, current frame or alternative, or ends a phase with open alternatives.
    fn advance(&mut self, model: &mut FrameState) -> Option<FrameAction>;
}

/// Read-only frame operations required by reaching analysis.
pub(crate) trait FrameLookupServicePort {
    /// What `frame` holds of `key`: its own slot, or the nearest one of the frames it was opened from.
    fn lookup(&self, model: &FrameModel, frame: FrameCode, key: NamespaceKey) -> Option<Reaching>;

    /// The frame, `frame` or one it was opened from, in which a wildcard import wrote the namespace of `scope`.
    fn wildcard_frame(
        &self,
        model: &FrameModel,
        frame: FrameCode,
        scope: Position,
    ) -> Option<FrameCode>;
}
