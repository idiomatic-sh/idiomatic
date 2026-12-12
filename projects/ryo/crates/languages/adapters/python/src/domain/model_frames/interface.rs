//! The `model_frames` concept's interface.

use super::types::FrameState;
use super::types::{FrameCode, FrameModel, NameAbsence, Reaching};
use crate::domain::model::types::{BindingPhaseKind, BindingSchedule, BindingStep};
use crate::domain::model_lexical::types::NamespaceKey;
use ryo_language::Integer;
use ryo_language::Position;

/// The `model_frames` concept interface.
pub(crate) trait ModelFrames {
    /// One frame interpreter for the requesting worker.
    type Interpreter<'i, I: ryo_language::Instruments + 'i, E: FrameEvents>: InterpretFrames;
    /// Select the worker and name-event output once for a whole schedule.
    fn interpreter<'i, I, E>(&self, instruments: &'i I, events: E) -> Self::Interpreter<'i, I, E>
    where
        I: ryo_language::Instruments,
        E: FrameEvents;

    /// Forgets the file's frames, keeping the buffers.
    fn clear(&self, model: &mut FrameModel);

    /// Opens a frame over `parent`.
    fn open(&self, model: &mut FrameModel, parent: Option<FrameCode>) -> FrameCode;

    /// What `frame` holds of `key`: its own slot, or the nearest one of the frames it was opened from.
    fn lookup(&self, model: &FrameModel, frame: FrameCode, key: NamespaceKey) -> Option<Reaching>;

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

    /// The frame, `frame` or one it was opened from, in which a wildcard import wrote the namespace of `scope`.
    fn wildcard_frame(
        &self,
        model: &FrameModel,
        frame: FrameCode,
        scope: Position,
    ) -> Option<FrameCode>;

    /// Joins the arms `arms` into `target`: a name is reached by what reaches it at the end of any arm, and may be absent
    /// when an arm leaves it so.
    fn join(&self, model: &mut FrameModel, target: FrameCode, arms: &[FrameCode]);
}

/// The frame interpreter owns control flow. Its output handles the language semantics of a name.
pub(crate) trait FrameEvents {
    /// Environments shared by the interpreter and the name actions.
    fn control(&mut self) -> &mut FrameState;
    /// Begin a deferred phase after its parent finishes.
    fn begin_phase(&mut self, kind: BindingPhaseKind);
    /// Process one name action in its active environment.
    fn observe(&mut self, frame: FrameCode, step: BindingStep, ordinal: Integer);
}

/// Interpret one whole schedule.
pub(crate) trait InterpretFrames {
    /// Return `None` if a required phase or branch environment is absent.
    fn interpret(&mut self, schedule: &BindingSchedule) -> Option<()>;
}
