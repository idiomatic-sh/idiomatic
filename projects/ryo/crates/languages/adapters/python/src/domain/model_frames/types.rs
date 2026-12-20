//! The types of the model's `frames` part: plain data, public fields and derives, with no constructor and no inherent impl.
use crate::domain::model::types::{BindingPhase, BindingPhaseKind, BindingStep};
use crate::domain::model_lexical::types::NamespaceKey;
use crate::domain::model_names::types::KeyHasher;
use ryo_language::Count;
use ryo_language::Instruments;
use ryo_language::Integer;
use ryo_language::Position;
use std::collections::HashMap;
use std::hash::BuildHasherDefault;
use std::iter::Enumerate;
use std::slice::Iter;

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
        step: BindingStep,
        /// Position in the schedule.
        ordinal: Integer,
        /// Kind of deferred phase, absent in the module.
        phase: Option<BindingPhaseKind>,
    },
    /// All control steps have been consumed.
    Complete,
}

/// A measured traversal borrowing the linked frame operations for one schedule.
pub(crate) struct FrameCursor<'s, F, I: Instruments> {
    /// Linked control operations.
    pub(crate) frames: &'s F,
    /// Provider kit closing the traversal point.
    pub(crate) instruments: &'s I,
    /// Open traversal measurement.
    pub(crate) mark: Option<I::Start>,
    /// Remaining control and name steps with their original ordinals.
    pub(crate) steps: Enumerate<Iter<'s, BindingStep>>,
    /// Deferred phases consumed in the order they begin.
    pub(crate) phases: Iter<'s, BindingPhase>,
    /// Current frame.
    pub(crate) frame: Option<FrameCode>,
    /// Current deferred phase, if any.
    pub(crate) phase: Option<BindingPhaseKind>,
}

/// Parent frame passed when opening a new evaluation frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ParentFrame {
    /// Opened as a child of an existing frame.
    Within(FrameCode),
    /// Opened as a root frame without a parent.
    Root,
}

impl From<Option<FrameCode>> for ParentFrame {
    fn from(value: Option<FrameCode>) -> Self {
        match value {
            Some(frame) => Self::Within(frame),
            None => Self::Root,
        }
    }
}

impl From<ParentFrame> for Option<FrameCode> {
    fn from(value: ParentFrame) -> Self {
        match value {
            ParentFrame::Within(frame) => Some(frame),
            ParentFrame::Root => None,
        }
    }
}

/// Outcome of advancing a frame schedule traversal by one step.
pub(crate) enum FrameStep {
    /// Produced the next frame action or completion marker.
    Action(FrameAction),
    /// Schedule traversal could not proceed due to missing frame state.
    Halted,
}

impl From<Option<FrameAction>> for FrameStep {
    fn from(value: Option<FrameAction>) -> Self {
        match value {
            Some(action) => Self::Action(action),
            None => Self::Halted,
        }
    }
}

impl From<FrameStep> for Option<FrameAction> {
    fn from(value: FrameStep) -> Self {
        match value {
            FrameStep::Action(action) => Some(action),
            FrameStep::Halted => None,
        }
    }
}

/// Outcome of looking up a namespace key across active frames.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum FrameLookup {
    /// A reaching binding slot was found.
    Found(Reaching),
    /// No frame holds a slot for the key.
    Unbound,
}

impl From<Option<Reaching>> for FrameLookup {
    fn from(value: Option<Reaching>) -> Self {
        match value {
            Some(reaching) => Self::Found(reaching),
            None => Self::Unbound,
        }
    }
}

impl From<FrameLookup> for Option<Reaching> {
    fn from(value: FrameLookup) -> Self {
        match value {
            FrameLookup::Found(reaching) => Some(reaching),
            FrameLookup::Unbound => None,
        }
    }
}

/// Outcome of locating the frame where a wildcard import wrote a scope's namespace.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum WildcardFrame {
    /// A wildcard import wrote the scope's namespace in this frame.
    Recorded(FrameCode),
    /// No frame recorded a wildcard import for the scope.
    Absent,
}

impl From<Option<FrameCode>> for WildcardFrame {
    fn from(value: Option<FrameCode>) -> Self {
        match value {
            Some(frame) => Self::Recorded(frame),
            None => Self::Absent,
        }
    }
}

impl From<WildcardFrame> for Option<FrameCode> {
    fn from(value: WildcardFrame) -> Self {
        match value {
            WildcardFrame::Recorded(frame) => Some(frame),
            WildcardFrame::Absent => None,
        }
    }
}
