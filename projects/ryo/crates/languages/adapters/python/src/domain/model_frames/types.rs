//! The types of the model's `frames` part: plain data, public fields and derives, with no constructor and no inherent impl.

use crate::domain::model_lexical::types::NamespaceKey;
use crate::domain::model_names::types::KeyHasher;
use ryo_language::{Count, Position};
use std::collections::HashMap;
use std::hash::BuildHasherDefault;

/// A place in the arena of reaching definitions.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct ReachPlace(pub u32);

impl From<ReachPlace> for usize {
    fn from(place: ReachPlace) -> Self {
        Self::try_from(place.0).unwrap_or(Self::MAX)
    }
}

/// Whether a name may be absent from a namespace at a point.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum NameAbsence {
    /// Every path bound it.
    Present,
    /// Some path left it unbound.
    Absent,
}

/// Whether what reaches a point is open.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Doubt {
    /// It is known.
    Certain,
    /// It is open.
    Uncertain,
}

/// The definitions of one name that can reach a point, as a range of the arena.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Reaching {
    /// The first.
    pub start: ReachPlace,
    /// One past the last.
    pub end: ReachPlace,
    /// Whether the name may also be absent.
    pub absence: NameAbsence,
    /// Whether the answer is open.
    pub doubt: Doubt,
}

/// One environment of the interpretation: a phase, or an arm of alternatives.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct FrameCode(pub u32);

impl From<FrameCode> for usize {
    fn from(code: FrameCode) -> Self {
        Self::try_from(code.0).unwrap_or(Self::MAX)
    }
}

/// A name of a namespace as one frame holds it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct SlotKey {
    /// The frame.
    pub frame: FrameCode,
    /// The namespace and the name.
    pub key: NamespaceKey,
}

/// One frame: what it changed over the frame it was opened from.
#[derive(Clone, Debug, Default)]
pub(crate) struct FlowFrame {
    /// The frame it was opened from; none for the module's.
    pub parent: Option<FrameCode>,
    /// The names it wrote, each once.
    pub touched: Vec<NamespaceKey>,
    /// The namespaces a wildcard import wrote in it.
    pub hazards: Vec<Position>,
}

/// The frames of one file's interpretation, cleared between files.
#[derive(Clone, Debug, Default)]
pub(crate) struct FrameModel {
    /// The frames, reused between files.
    pub frames: Vec<FlowFrame>,
    /// How many frames this file has opened.
    pub active: Count,
    /// What each frame holds of each name it wrote.
    pub slots: HashMap<SlotKey, Reaching, BuildHasherDefault<KeyHasher>>,
    /// The reaching definitions the slots point into.
    pub arena: Vec<Position>,
    /// The definitions of one name being joined.
    pub union: Vec<Position>,
    /// The names being joined.
    pub keys: Vec<NamespaceKey>,
}

/// Alternatives that are open: the frame they join into, and where their arms start among the open arms.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct OpenBranch {
    /// The frame the arms join into.
    pub target: FrameCode,
    /// Where its arms start.
    pub arms: Count,
}

/// Reusable environments and control stack for a file's frame schedule.
#[derive(Clone, Debug, Default)]
pub(crate) struct FrameState {
    /// The environments opened for phases and branches.
    pub frames: FrameModel,
    /// The last frame of each finished phase, by the phase's root.
    pub phase_frames: HashMap<Position, FrameCode, BuildHasherDefault<KeyHasher>>,
    /// The open alternatives, innermost last.
    pub branches: Vec<OpenBranch>,
    /// The finished arms of the open alternatives.
    pub arms: Vec<FrameCode>,
}

/// Result of interpreting control steps up to a name action.
pub(crate) enum FrameAction {
    /// A name to observe in its current phase.
    Name {
        /// Active branch or module.
        frame: FrameCode,
        /// The action in source order.
        step: crate::domain::model::types::BindingStep,
        /// Position in the schedule.
        ordinal: ryo_language::Integer,
        /// Kind of deferred phase, absent in the module.
        phase: Option<crate::domain::model::types::BindingPhaseKind>,
    },
    /// All control steps have been consumed.
    Complete,
}

/// A measured traversal borrowing the linked frame operations for one schedule.
pub(crate) struct FrameCursor<'s, F, I: ryo_language::Instruments> {
    /// Linked control operations.
    pub(crate) frames: &'s F,
    /// Provider kit closing the traversal point.
    pub(crate) instruments: &'s I,
    /// Open traversal measurement.
    pub(crate) mark: Option<I::Start>,
    /// Remaining control and name steps with their original ordinals.
    pub(crate) steps:
        std::iter::Enumerate<std::slice::Iter<'s, crate::domain::model::types::BindingStep>>,
    /// Deferred phases consumed in the order they begin.
    pub(crate) phases: std::slice::Iter<'s, crate::domain::model::types::BindingPhase>,
    /// Current frame.
    pub(crate) frame: Option<FrameCode>,
    /// Current deferred phase, if any.
    pub(crate) phase: Option<crate::domain::model::types::BindingPhaseKind>,
}
