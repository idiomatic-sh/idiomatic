//! Immutable shared decision graph. All offsets are local to this program.
use regex::bytes::Regex;
use ryo_language::SyntaxProperty;
use ryo_plan::pattern_plan::types::{
    CaptureMode, MatchCondition, MatchExtent, Navigation, PolicyRequest, Seal, Wrapper,
};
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
    /// Intervening productions that mask this descendant subscription.
    pub(crate) stops: Vec<u32>,
    /// Target continuation.
    pub(crate) target: ContinuationId,
    /// Which events can witness this edge.
    pub(crate) axis: Navigation,
    /// Regular wrapper path.
    pub(crate) through: Option<Wrapper>,
    /// Number of captures carried by each witness.
    pub(crate) width: usize,
    /// Kind mask of targets and permitted wrappers.
    pub(crate) kinds: u64,
    /// Reduction at leave.
    pub(crate) seal: Seal,
}

/// How far to retain a successful witness.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Retention {
    /// Terminal with no subscribers.
    Terminal,
    /// Deliver to the current enclosing scope.
    Scope,
    /// Retain for following siblings as well.
    Siblings,
}

/// First event at which a state can accumulate evidence.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ReductionStart {
    /// Entry activates sibling history, wrapper paths or subscriptions.
    Entry,
    /// A direct witness is necessary for the reduction to succeed.
    Child,
}

/// The residual checks for one sharing class.
#[derive(Clone, Debug)]
pub(crate) struct Continuation {
    /// Dispatch kinds for determining the nearest enclosing production.
    pub(crate) kinds: Vec<u32>,
    /// Whether this terminal waits for an enclosing or following close.
    pub(crate) delayed: bool,
    /// Necessary direct children whose entire kind domain maps to one bit.
    pub(crate) required_kinds: u64,
    /// No reductions are needed until a direct child succeeds.
    pub(crate) reduction: ReductionStart,
    /// Minimum number of prior witnesses needed by any viable match.
    pub(crate) minimum_history: usize,
    /// Required and forbidden patterns over the selected slice.
    pub(crate) required: Vec<Regex>,
    /// Patterns which exclude the node.
    pub(crate) forbidden: Vec<Regex>,
    /// Optional byte projection.
    pub(crate) projection: Option<Regex>,
    /// A direct transition can observe the next child.
    pub(crate) children: u64,
    /// Edge slots that install descendant subscriptions.
    pub(crate) descendant_slots: Vec<usize>,
    /// Child windows.
    pub(crate) edges: Vec<Edge>,
    /// Number of captures in a complete binding.
    pub(crate) width: usize,
    /// Which binding to deliver.
    pub(crate) bind: CaptureMode,
    /// Whether any consumer can start this state outside a child path.
    pub(crate) independent: bool,
    /// Lifetime of a completed witness.
    pub(crate) retention: Retention,
    /// Optional start line.
    pub(crate) line: Option<Count>,
    /// Match the first non-whitespace element on a line.
    pub(crate) line_head: bool,
    /// Backward sibling demand for direct child transitions.
    pub(crate) peers: Vec<(u64, ContinuationId)>,
    /// Exact spelling for productions that also require child reductions.
    pub(crate) source: Option<Vec<u8>>,
    /// Terminal subscribers.
    pub(crate) emit: RuleBitset,
}

/// Nonempty intersection word in a kind or tag branch.
#[derive(Clone, Debug)]
pub(crate) struct DispatchWord {
    /// Offset in the enabled-state bitset.
    pub(crate) index: usize,
    /// States accepting this kind and operator.
    pub(crate) bits: u64,
}

/// Operator dispatch at entry.
#[derive(Clone, Debug, Default)]
pub(crate) struct TagSwitch {
    /// Smallest sibling history necessary to observe this leaf kind.
    pub(crate) minimum_history: usize,
    /// Exact incoming child transitions independent of local reductions.
    pub(crate) triggered: Vec<Vec<(Navigation, ContinuationId)>>,
    /// Direct reductions receiving their first and subsequent successful witnesses.
    pub(crate) receivers: BTreeMap<usize, Vec<(ContinuationId, usize)>>,
    /// Child transitions grouped by mandatory child kinds.
    pub(crate) demands: Vec<(u64, u64)>,
    /// Union of child transitions of these roots.
    pub(crate) triggers: u64,
    /// Unconstrained independent arms, intersected once at compile time.
    pub(crate) roots: Vec<DispatchWord>,
    /// Unconstrained arms.
    pub(crate) any: Vec<DispatchWord>,
    /// Provider tags.
    pub(crate) exact: BTreeMap<u16, Vec<DispatchWord>>,
}

/// Dense provider kind dispatch.
#[derive(Clone, Debug, Default)]
pub(crate) struct KindSwitch(pub(crate) Vec<TagSwitch>);

/// Shared pack, executable without a relational plan or syntax tree.
#[derive(Clone, Debug, Default)]
pub struct AnchorProgram {
    /// Maximum reduction count of one state.
    pub(crate) reduction_width: usize,
    /// States that need no parent subscription.
    pub(crate) independent: RuleBitset,
    /// Whether any arm consumes token leaves.
    pub(crate) leaves: bool,
    /// Kinds reachable independently of the parent.
    pub(crate) starts: Vec<usize>,
    /// Kind and state pairs enabled only inside a particular scope.
    pub(crate) scopes: Vec<Vec<(usize, ContinuationId)>>,
    /// Direct child demand by parent and child grammar index.
    pub(crate) children: Vec<Vec<bool>>,
    /// Productions requiring direct-child lookahead.
    pub(crate) lookahead: Vec<bool>,
    /// Kinds whose children carry field constraints.
    pub(crate) fields: Vec<bool>,
    /// Entry decisions.
    pub(crate) enter: KindSwitch,
    /// Continuations indexed by their canonical state.
    pub(crate) code: Vec<Continuation>,
    /// Suppression requests in rule order.
    pub(crate) flows: Vec<CandidateFlow>,
    /// Shared grammar for all comment policies in this pack.
    pub(crate) comments: Option<CommentGrammar>,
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
    /// The selected grammar cannot supply this contextual column.
    UnsupportedProperty(SyntaxProperty),
    /// Conflicting source tests.
    ConflictingTests,
    /// An ancestor test requires information only available after it closes.
    OpenAncestor,
    /// A wrapper or scope combination has no valid bound transition.
    InvalidPath,
}

/// Compiled once for the entire pack.
#[derive(Clone, Debug)]
pub(crate) struct CommentGrammar {
    /// Named action and list captures.
    pub(crate) directive: Regex,
    /// Named entry capture.
    pub(crate) entry: Regex,
}

/// One subscriber's operations on a surviving match.
#[derive(Clone, Debug)]
pub(crate) struct CandidateFlow {
    /// Rule owning this projection.
    pub(crate) rule: usize,
    /// Output interval.
    pub(crate) extent: MatchExtent,
    /// Tests independent of catalog facts and expansion.
    pub(crate) early: Vec<Guard>,
    /// A collection can project subranges of an original capture.
    pub(crate) collection: bool,
    /// This flow needs grouped witnesses.
    pub(crate) aggregate: bool,
    /// Typed tests over captured inputs.
    pub(crate) conditions: Vec<Guard>,
    /// Optional suppression demand.
    pub(crate) suppression: Option<PolicyRequest>,
    /// Identifier in the pack's directive grammar.
    pub(crate) comment: Option<DirectiveName>,
    /// Reads that require the original parser context.
    pub(crate) contextual: Vec<CatalogRead>,
}

/// A catalog property requested for one operand.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct CatalogRead {
    /// Binding in the candidate tuple.
    pub(crate) slot: Count,
    /// Closed provider property.
    pub(crate) property: SyntaxProperty,
}

/// Pattern compilation is independent of the number of input files.
#[derive(Clone, Debug)]
pub(crate) struct Guard {
    /// Unique reads required by this test.
    pub(crate) reads: Vec<CatalogRead>,
    /// Typed comparison.
    pub(crate) condition: MatchCondition,
    /// Compiled expression for regex comparisons.
    pub(crate) pattern: Option<Regex>,
}

/// A captured range in source coordinates.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Capture {
    /// Position among the witnesses for this field.
    pub field_index: Count,
    /// Slot in the compiled terminal.
    pub slot: Count,
    /// Preorder identity.
    pub id: u32,
    /// Inclusive start.
    pub start: u32,
    /// Exclusive end.
    pub end: u32,
}

/// A complete set of correlated ranges, prior to candidate evaluation.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AnchorHit {
    /// Terminal subscriber.
    pub rule: usize,
    /// Captures in dense slot order.
    pub bindings: Vec<Capture>,
}

/// Canonical pack spelling in a comment list.
type DirectiveName = Box<str>;
