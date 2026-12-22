//! Immutable shared decision graph. All offsets are local to this program.
use regex::bytes::Regex;
use ryo_plan::pattern_plan::types::{CaptureMode, Navigation, PolicyRequest, Seal, Wrapper};
use ryo_table::table::types::Count;
use std::collections::BTreeMap;

/// Index of a shared continuation.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct ContinuationId(pub(crate) usize);

/// Subscribers to one terminal binding, grouped in words of 64 rules.
#[derive(Clone, Debug, Default)]
pub(crate) struct RuleBitset(pub(crate) Vec<u64>);

/// Field and scope transition from the current node to a nested witness.
#[derive(Clone, Debug)]
pub(crate) struct Edge {
    /// Target continuation.
    pub(crate) target: ContinuationId,
    /// Which events can witness this edge.
    pub(crate) axis: Navigation,
    /// Regular wrapper path.
    pub(crate) through: Option<Wrapper>,
    /// Whether this edge carries the output.
    pub(crate) output: CaptureMode,
    /// Reduction at leave.
    pub(crate) seal: Seal,
}

/// The residual checks for one sharing class.
#[derive(Clone, Debug)]
pub(crate) struct Continuation {
    /// Required and forbidden patterns over the selected slice.
    pub(crate) required: Vec<Regex>,
    /// Patterns which exclude the node.
    pub(crate) forbidden: Vec<Regex>,
    /// Optional byte projection.
    pub(crate) projection: Option<Regex>,
    /// Child windows.
    pub(crate) edges: Vec<Edge>,
    /// Whether this continuation carries any projected binding.
    pub(crate) output: CaptureMode,
    /// Which binding to deliver.
    pub(crate) bind: CaptureMode,
    /// Whether any consumer needs delivery outside the immediate parent.
    pub(crate) deep: bool,
    /// Whether a parent has subscribed.
    pub(crate) used: bool,
    /// Optional start line.
    pub(crate) line: Option<Count>,
    /// Exact spelling for productions that also require child reductions.
    pub(crate) source: Option<Vec<u8>>,
    /// Terminal subscribers.
    pub(crate) emit: RuleBitset,
}

/// Exact byte arms compare against a borrowed slice at leave.
#[derive(Clone, Debug, Default)]
pub(crate) struct ByteSwitch {
    /// Unconstrained arms.
    pub(crate) any: Vec<ContinuationId>,
    /// Arms indexed by source spelling.
    pub(crate) exact: BTreeMap<Vec<u8>, Vec<ContinuationId>>,
}

/// Operator dispatch at entry.
#[derive(Clone, Debug, Default)]
pub(crate) struct TagSwitch {
    /// Unconstrained arms.
    pub(crate) any: ByteSwitch,
    /// Provider tags.
    pub(crate) exact: BTreeMap<u16, ByteSwitch>,
}

/// Dense provider kind dispatch.
#[derive(Clone, Debug, Default)]
pub(crate) struct KindSwitch(pub(crate) Vec<TagSwitch>);

/// Shared pack, executable without a relational plan or syntax tree.
#[derive(Clone, Debug, Default)]
pub struct AnchorProgram {
    /// Whether any arm consumes token leaves.
    pub(crate) leaves: bool,
    /// Entry decisions.
    pub(crate) enter: KindSwitch,
    /// Continuations indexed by their canonical state.
    pub(crate) code: Vec<Continuation>,
    /// Suppression requests in rule order.
    pub(crate) flows: Vec<Option<PolicyRequest>>,
    /// Whether any nested match needs preceding siblings.
    pub(crate) siblings: Vec<ContinuationId>,
    /// Whether start-line tests require a line counter.
    pub(crate) lines: bool,
}

/// A projected node in the caller's borrowed file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BoundCandidate {
    /// Output rule ordinal.
    pub rule: usize,
    /// Preorder identity.
    pub id: u32,
    /// First byte.
    pub start: u32,
    /// Exclusive end.
    pub end: u32,
}

/// A condition which cannot be scheduled on a balanced source.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ScheduleError {
    /// Malformed expression or missing capture group.
    InvalidExpression,
    /// Conflicting source tests.
    ConflictingTests,
    /// An ancestor test requires information only available after it closes.
    OpenAncestor,
    /// A wrapper or scope combination has no valid bound transition.
    InvalidPath,
}
