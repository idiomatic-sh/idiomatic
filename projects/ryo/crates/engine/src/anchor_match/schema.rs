//! State scoped to currently open grammar nodes.
use crate::pack_compile::schema::{AnchorHit, AnchorProgram, Capture, ContinuationId, Guard};
use ryo_language::author::types::ByteSlice;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_visit::schema::SyntaxNode;
use ryo_plan::pattern_plan::types::Wrapper;

use ryo_language::walk::concepts::syntax_stream::schema::{
    ExpressionKey, FloatPrecision, SyntaxValue,
};
use ryo_language::{NameText, SyntaxProperty};
use ryo_table::table::types::Count;
use std::borrow::Cow;
use std::cell::OnceCell;
use std::ops::Range;
/// A reduction scoped to one edge of a continuation.
#[derive(Default, Debug)]
pub(super) struct Witnesses {
    /// Matched elements, including witnesses without projected slots.
    pub(super) count: usize,
    /// Candidate slots carried through this edge.
    pub(super) slots: Vec<Capture>,
    /// The nearest enclosing production has closed.
    pub(super) closed: bool,
    /// Earliest matched preorder id.
    pub(super) first: Option<u32>,
    /// Latest matched preorder id.
    pub(super) last: Option<u32>,
}

/// Active continuation and its local counters.
#[derive(Debug)]
pub(super) struct LiveMatch {
    /// Compiled program counter.
    pub(super) state: ContinuationId,
    /// One reduction per nested pattern.
    pub(super) edges: Vec<Witnesses>,
}

/// Stack frame for an open production.
#[derive(Debug)]
pub(super) struct AnchorFrame {
    /// Source position, field and grammar decisions.
    pub(super) node: SyntaxNode,
    /// Line at entry.
    pub(super) line: Count,
    /// First descendant subscription installed by this scope.
    pub(super) mark: usize,
    /// Depth of unobserved scopes immediately above this frame.
    pub(super) gap: usize,
    /// Available direct kinds supplied by grammar lookahead.
    pub(super) available: u64,
    /// Direct child transitions can start here.
    pub(super) children: u64,
    /// Inherited transitions through consecutive wrappers only.
    pub(super) inherited: Vec<Subscription>,

    /// Active child-dependent states, before any reduction is needed.
    pub(super) latent: Vec<ContinuationId>,
    /// Flat storage for preceding sibling captures at this depth.
    pub(super) history: Vec<Capture>,
    /// Independent reductions materialized by a completed direct witness.
    pub(super) witnessed: Vec<LiveMatch>,
    /// Viable continuations.
    pub(super) live: Vec<LiveMatch>,
    /// Only preceding siblings requested by an after edge.
    pub(super) previous: Vec<MatchedSibling>,
    /// Descendant terminals awaiting this closing event.
    pub(super) pending: Vec<WaitingMatch>,
}

/// Only siblings selected by an explicit backward edge.
#[derive(Debug)]
pub(super) struct MatchedSibling {
    /// Matching continuation.
    pub(super) state: ContinuationId,
    /// Source position.
    pub(super) node: SyntaxNode,
    /// Projected ranges in the owning frame's history.
    pub(super) bindings: Range<usize>,
}

/// A locally successful terminal whose enclosing scope has yet to close.
#[derive(Debug)]
pub(super) struct WaitingMatch {
    /// Original element.
    pub(super) node: SyntaxNode,
    /// Immediate parent identity for following-sibling evidence.
    pub(super) parent: usize,
    /// Deferred edge counters.
    pub(super) active: LiveMatch,
    /// Local captures.
    pub(super) bindings: Vec<Capture>,
}

/// Address of a reduction on the open stack. Live entries stay ordered until leave.
#[derive(Clone, Copy, Debug)]
pub(super) struct Subscription {
    /// Depth of the owning frame.
    pub(super) depth: usize,
    /// Owner's active state slot.
    pub(super) active: usize,
    /// Reduction slot.
    pub(super) edge: usize,
    /// Target kind mask including wrappers.
    pub(super) kinds: u64,
    /// Requested target.
    pub(super) state: ContinuationId,
    /// Repeated wrapper, absent for descendants.
    pub(super) wrapper: Option<Wrapper>,
}

/// Mutable state of one traversal.
pub(super) struct AnchorTraversal<'a> {
    /// Immutable machine.
    pub(super) program: &'a AnchorProgram,
    /// Source bytes retained by the caller.
    pub(super) source: ByteSlice<'a>,
    /// Direct kind signature for the next opening production.
    pub(super) available: u64,
    /// Depth of consecutive events with no active transition.
    pub(super) ignored_depth: usize,
    /// Reusable state owned by this visit.
    pub(super) arena: Arena,
    /// Emitted node slots.
    pub(super) emitted: Vec<AnchorHit>,
    /// Number of live frames in the reusable stack.
    pub(super) depth: usize,
    /// Last byte counted for line tests.
    pub(super) scanned: u32,
    /// Running one-based line.
    pub(super) line: Count,
    /// First protocol error. No output can escape a failed visit.
    pub(super) status: Result<(), WalkError>,
}

/// All allocations surviving a completed visit. Only open scopes occupy slots.
#[derive(Default, Debug)]
pub(super) struct Subscriptions {
    /// Root demand plus the number of active requests for each kind.
    pub(super) demand: Vec<usize>,
    /// Scoped roots and sibling targets indexed by kind.
    pub(super) scoped: Vec<Vec<ContinuationId>>,
    /// Stack of bucket changes for constant time per unsubscription.
    pub(super) registered: Vec<usize>,
    /// Descendant subscriptions indexed by the incoming grammar kind.
    pub(super) descendants: Vec<Vec<Subscription>>,
}
/// Sparse bitset. Each event writes only the words reached by its incoming edges.
#[derive(Debug, Default)]
pub(super) struct Enabled {
    /// Current event, advanced even for an event with no incoming edges.
    pub(super) generation: usize,
    /// Last generation with an incoming edge.
    pub(super) active: usize,
    /// Generation and union of selected and independent bits by program word.
    pub(super) words: Vec<(usize, u64)>,
}

/// Stack and reduction storage retained by the worker.
#[derive(Default)]
pub(super) struct Arena {
    /// Reachable states for one event, indexed by compiled program counter.
    pub(super) enabled: Enabled,
    /// Live kind subscriptions.
    pub(super) subscriptions: Subscriptions,
    /// Recycled reduction vectors by edge count.
    pub(super) reductions: Vec<Vec<Vec<Witnesses>>>,
    /// Live ancestor stack.
    pub(super) stack: Vec<AnchorFrame>,
    /// Reusable intermediate ranges for the current reduction.
    pub(super) bindings: Vec<Capture>,
    /// Product of correlated child choices.
    pub(super) product: Vec<Capture>,
}

/// Completed continuation and its currently subscribed scopes.
#[derive(Debug)]
pub struct WitnessDelivery<'a> {
    /// Compiled graph.
    pub(super) program: &'a AnchorProgram,
    /// Enclosing scopes.
    pub(super) ancestors: &'a mut [AnchorFrame],
    /// Active descendant requests.
    pub(super) descendants: &'a [Subscription],
    /// Waiting terminals at the current depth.
    pub(super) pending: &'a mut [WaitingMatch],
    /// Available reduction records.
    pub(super) reductions: &'a mut [Vec<Vec<Witnesses>>],
    /// Completed state.
    pub(super) state: ContinuationId,
    /// Completed input.
    pub(super) node: SyntaxNode,
    /// Matched slots.
    pub(super) bindings: &'a [Capture],
}

/// Input for a single grammar transition.
#[derive(Debug)]
pub struct AnchorEntry<'a> {
    /// Compiled transitions.
    pub(super) program: &'a AnchorProgram,
    /// Open frames including the new node.
    pub(super) path: &'a mut [AnchorFrame],
    /// Live registrations for sibling and descendant requests.
    pub(super) subscriptions: &'a mut Subscriptions,
    /// Available reduction records.
    pub(super) reductions: &'a mut [Vec<Vec<Witnesses>>],
    /// Set of enabled states for this node.
    pub(super) enabled: &'a mut Enabled,
}

/// Native source index.
type SourceIndex = usize;
/// Source bytes.
type SourceBytes = [u8];
/// Signed scalar domain.
type SignedValue = i64;
/// One capture tuple and the operands available at this evaluation stage.
#[derive(Debug)]
pub struct GuardTest<'a> {
    /// Compiled condition.
    pub(crate) guard: &'a Guard,
    /// Capture tuple.
    pub(crate) bindings: &'a [Capture],
    /// Original file bytes.
    pub(crate) source: &'a SourceBytes,
    /// File path and shared coordinate index.
    pub(crate) file: &'a FileCoordinates<'a>,
    /// Materialized properties.
    pub(crate) values: &'a [(Count, SyntaxProperty, SyntaxValue)],
    /// Result of a grouped expression when present.
    pub(crate) maximum: Option<SignedValue>,
}
/// File identity and shared lazy newline index.
#[derive(Debug)]
pub struct FileCoordinates<'a> {
    /// Relative path.
    pub(crate) file: NameText<'a>,
    /// Offsets of line starts.
    pub(crate) starts: OnceCell<SourceLineOffsets>,
}
impl<'a> From<NameText<'a>> for FileCoordinates<'a> {
    fn from(file: NameText<'a>) -> Self {
        Self {
            file,
            starts: OnceCell::new(),
        }
    }
}
/// Start of each source line, including the first.
#[derive(Debug)]
pub(crate) struct SourceLineOffsets(pub(crate) Vec<SourceIndex>);
impl From<&SourceBytes> for SourceLineOffsets {
    fn from(source: &SourceBytes) -> Self {
        Self(
            std::iter::once(0)
                .chain(
                    source
                        .iter()
                        .enumerate()
                        .filter_map(|(index, byte)| (*byte == b'\n').then_some(index + 1)),
                )
                .collect(),
        )
    }
}

/// Canonical ordered bytes.
type OrderKey = str;
/// Borrowed scalar values never enter a symbol dictionary.
#[derive(PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum GuardValue<'a> {
    /// Byte slice in the rule or source.
    Bytes(Cow<'a, SourceBytes>),
    /// Coordinate or arithmetic result.
    Number(SignedValue),
    /// Contextual expression comparison.
    Expression(&'a ExpressionKey),
    /// Compare inferred floating literals at the precision of their peer.
    Float(&'a OrderKey, &'a FloatPrecision),
}
